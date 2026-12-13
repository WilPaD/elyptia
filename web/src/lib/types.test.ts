import { describe, expect, it } from 'vitest'
import { fieldsForList, type CustomField } from './types'

const f = (id: number, scope: Partial<CustomField> = {}): CustomField => ({ id, space_id: 1, name: `c${id}`, kind: 'text', options: [], position: id, ...scope })

describe('fieldsForList', () => {
  const fields = [f(1), f(2, { list_id: 10 }), f(3, { folder_id: 5 }), f(4, { list_id: 11 })]
  it('los del espacio, los de su carpeta y los suyos', () => {
    expect(fieldsForList(fields, { id: 10, folder_id: 5 }).map((x) => x.id)).toEqual([1, 2, 3])
    expect(fieldsForList(fields, { id: 12, folder_id: null }).map((x) => x.id)).toEqual([1])
    expect(fieldsForList(fields, null).map((x) => x.id)).toEqual([1])
  })
})
