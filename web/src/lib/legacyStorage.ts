// El proyecto se llamaba «Orbita». Lo que este navegador guardó con ese nombre pasa, una sola vez,
// al nombre actual: las preferencias (localStorage), la base sin conexión (cola de cambios, caché)
// y las copias de los docs. Debe ejecutarse antes de arrancar la app: nada abre aún esas bases.

const OLD = 'orbita'
const NEW = 'elyptia'
const OFFLINE_DB = '-offline'
const YDOC_PREFIX = '-ydoc-'

function renamed(name: string): string {
  return NEW + name.slice(OLD.length)
}

function migrateLocalStorage() {
  for (const key of Object.keys(localStorage)) {
    if (!key.startsWith(`${OLD}.`) && !key.startsWith(`${OLD}-`)) continue
    const value = localStorage.getItem(key)
    if (value !== null && localStorage.getItem(renamed(key)) === null) localStorage.setItem(renamed(key), value)
    localStorage.removeItem(key)
  }
}

function done<T>(req: IDBRequest<T>): Promise<T> {
  return new Promise((resolve, reject) => {
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
  })
}

function openDb(name: string, version?: number, upgrade?: (db: IDBDatabase) => void): Promise<IDBDatabase> {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open(name, version)
    req.onupgradeneeded = () => upgrade?.(req.result)
    req.onsuccess = () => resolve(req.result)
    req.onerror = () => reject(req.error)
    req.onblocked = () => reject(new Error(`${name} está abierta en otra pestaña`))
  })
}

interface StoreCopy {
  name: string
  keyPath: string | string[] | null
  autoIncrement: boolean
  indexes: { name: string; keyPath: string | string[]; unique: boolean; multiEntry: boolean }[]
  keys: IDBValidKey[]
  values: unknown[]
}

/** Los nombres de las copias de los docs guardados en la base sin conexión (meta `ydocs` y `ydocDirty`). */
function renameDocNames(store: string, key: IDBValidKey, value: unknown): unknown {
  if (store !== 'meta') return value
  const fix = (n: string) => (n.startsWith(OLD + YDOC_PREFIX) ? renamed(n) : n)
  if (key === 'ydocs' && Array.isArray(value)) return value.map((n) => (typeof n === 'string' ? fix(n) : n))
  if (key === 'ydocDirty' && value && typeof value === 'object') {
    return Object.fromEntries(Object.entries(value).map(([n, id]) => [fix(n), id]))
  }
  return value
}

/** Copia una base entera (almacenes, índices y registros) con otro nombre y borra la original. */
async function copyDb(from: string, to: string) {
  const src = await openDb(from)
  const stores: StoreCopy[] = []
  for (const name of Array.from(src.objectStoreNames)) {
    const os = src.transaction(name, 'readonly').objectStore(name)
    stores.push({
      name,
      keyPath: os.keyPath,
      autoIncrement: os.autoIncrement,
      indexes: Array.from(os.indexNames).map((i) => {
        const idx = os.index(i)
        return { name: i, keyPath: idx.keyPath, unique: idx.unique, multiEntry: idx.multiEntry }
      }),
      // Ambas listas salen en el orden de las claves, así que se corresponden.
      keys: await done(os.getAllKeys()),
      values: await done(src.transaction(name, 'readonly').objectStore(name).getAll()),
    })
  }
  const version = src.version
  src.close()

  const dst = await openDb(to, version, (db) => {
    for (const s of stores) {
      if (db.objectStoreNames.contains(s.name)) continue
      const os = db.createObjectStore(s.name, { keyPath: s.keyPath ?? undefined, autoIncrement: s.autoIncrement })
      for (const i of s.indexes) os.createIndex(i.name, i.keyPath, { unique: i.unique, multiEntry: i.multiEntry })
    }
  })
  if (stores.length) {
    const tx = dst.transaction(stores.map((s) => s.name), 'readwrite')
    for (const s of stores) {
      const os = tx.objectStore(s.name)
      s.keys.forEach((key, i) => {
        const value = renameDocNames(s.name, key, s.values[i])
        if (s.keyPath === null) os.put(value, key)
        else os.put(value)
      })
    }
    await new Promise<void>((resolve, reject) => {
      tx.oncomplete = () => resolve()
      tx.onerror = tx.onabort = () => reject(tx.error)
    })
  }
  dst.close()
  await new Promise<void>((resolve) => {
    const req = indexedDB.deleteDatabase(from)
    req.onsuccess = req.onerror = req.onblocked = () => resolve()
  })
}

async function migrateIndexedDb() {
  if (typeof indexedDB === 'undefined' || typeof indexedDB.databases !== 'function') return
  const existing = new Set((await indexedDB.databases()).map((d) => d.name).filter((n): n is string => !!n))
  const old = [...existing].filter((n) => n === OLD + OFFLINE_DB || n.startsWith(OLD + YDOC_PREFIX))
  for (const name of old) {
    // Si ya existe la nueva, la antigua es un resto: se deja como está.
    if (existing.has(renamed(name))) continue
    try {
      await copyDb(name, renamed(name))
    } catch (e) {
      // Sin una copia a medias: la antigua sigue intacta y se reintenta en el próximo arranque.
      indexedDB.deleteDatabase(renamed(name))
      throw e
    }
  }
}

/** Pasa al nombre actual lo guardado con el anterior. Nunca impide arrancar la app. */
export async function migrateLegacyStorage(): Promise<void> {
  try {
    migrateLocalStorage()
  } catch (e) {
    console.warn('No se pudieron migrar las preferencias de Orbita', e)
  }
  try {
    await migrateIndexedDb()
  } catch (e) {
    console.warn('No se pudieron migrar los datos sin conexión de Orbita', e)
  }
}
