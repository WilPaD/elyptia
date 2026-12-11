import { afterEach, describe, expect, it, vi } from 'vitest'
import { api, ApiError, toQuery } from './api'

afterEach(() => vi.unstubAllGlobals())

function mockFetch(status: number, body?: unknown) {
  const fn = vi.fn(async () =>
    new Response(body === undefined ? null : JSON.stringify(body), {
      status,
      headers: { 'Content-Type': 'application/json' },
    }),
  )
  vi.stubGlobal('fetch', fn)
  return fn
}

describe('toQuery', () => {
  it('omite valores vacíos', () => {
    expect(toQuery({ list_id: 3, q: '', top_level: true, x: undefined })).toBe('?list_id=3&top_level=true')
    expect(toQuery({})).toBe('')
  })
})

describe('api', () => {
  it('usa la API v1 y envía JSON', async () => {
    const fetch = mockFetch(200, { id: 1 })
    await api.updateTask(7, { due_date: null })
    expect(fetch).toHaveBeenCalledWith('/api/v1/tasks/7', {
      method: 'PATCH',
      headers: { 'Content-Type': 'application/json' },
      body: '{"due_date":null}',
    })
  })

  it('convierte los errores del servidor en ApiError con su mensaje', async () => {
    mockFetch(400, { error: 'fecha inválida' })
    const err = await api.createTask({ title: 'x' }).catch((e: unknown) => e)
    expect(err).toBeInstanceOf(ApiError)
    expect((err as ApiError).status).toBe(400)
    expect((err as ApiError).message).toBe('fecha inválida')
  })

  it('204 devuelve undefined', async () => {
    mockFetch(204)
    await expect(api.deleteTask(1)).resolves.toBeUndefined()
  })
})
