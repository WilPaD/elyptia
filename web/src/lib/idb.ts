// Almacén clave-valor mínimo sobre IndexedDB (con memoria como alternativa, p. ej. en los tests).

const DB_NAME = 'elyptia-offline'
const STORES = ['cache', 'meta'] as const
type Store = (typeof STORES)[number]

let dbPromise: Promise<IDBDatabase | null> | null = null
const memory: Record<Store, Map<string, unknown>> = { cache: new Map(), meta: new Map() }

function open(): Promise<IDBDatabase | null> {
  if (typeof indexedDB === 'undefined') return Promise.resolve(null)
  dbPromise ??= new Promise((resolve) => {
    const req = indexedDB.open(DB_NAME, 1)
    req.onupgradeneeded = () => {
      for (const s of STORES) if (!req.result.objectStoreNames.contains(s)) req.result.createObjectStore(s)
    }
    req.onsuccess = () => resolve(req.result)
    // Modo privado u otro error: se trabaja en memoria.
    req.onerror = () => resolve(null)
  })
  return dbPromise
}

function run<T>(store: Store, mode: IDBTransactionMode, fn: (s: IDBObjectStore) => IDBRequest<T>): Promise<T | undefined> {
  return open().then(
    (db) =>
      new Promise<T | undefined>((resolve) => {
        if (!db) return resolve(undefined)
        const req = fn(db.transaction(store, mode).objectStore(store))
        req.onsuccess = () => resolve(req.result)
        req.onerror = () => resolve(undefined)
      }),
  )
}

export async function idbGet<T>(store: Store, key: string): Promise<T | undefined> {
  if (!(await open())) return memory[store].get(key) as T | undefined
  return run<T>(store, 'readonly', (s) => s.get(key) as IDBRequest<T>)
}

export async function idbSet(store: Store, key: string, value: unknown): Promise<void> {
  if (!(await open())) {
    memory[store].set(key, value)
    return
  }
  await run(store, 'readwrite', (s) => s.put(value, key))
}

export async function idbDelete(store: Store, key: string): Promise<void> {
  if (!(await open())) {
    memory[store].delete(key)
    return
  }
  await run(store, 'readwrite', (s) => s.delete(key))
}

export async function idbKeys(store: Store): Promise<string[]> {
  if (!(await open())) return [...memory[store].keys()]
  return ((await run(store, 'readonly', (s) => s.getAllKeys())) ?? []).map(String)
}

export async function idbClear(store: Store): Promise<void> {
  if (!(await open())) {
    memory[store].clear()
    return
  }
  await run(store, 'readwrite', (s) => s.clear())
}
