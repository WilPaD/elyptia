import { expect, it } from 'vitest'
import { base64UrlToBytes } from './push'

it('convierte la clave VAPID de base64url a bytes', () => {
  const bytes = base64UrlToBytes('BCVxsr7N_eNgVRqvHtD0zTZsEc6-VV-JvLexhqUzORcxaOzi6-AYWXvTBHm4bjyPjs7Vd8pZGH6SRpkNtoIAiw4')
  expect(bytes.length).toBe(65)
  expect(bytes[0]).toBe(4)
  expect(Array.from(base64UrlToBytes('_-8'))).toEqual([255, 239])
})
