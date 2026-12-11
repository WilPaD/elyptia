// Tipos de la API v1 (reflejan crates/core/src/models.rs).

export interface Space {
  id: number
  name: string
  color: string
  position: number
  created_at: string
}

export interface Status {
  id: number
  list_id: number
  name: string
  color: string
  position: number
  is_done: boolean
}

export interface List {
  id: number
  space_id: number
  name: string
  position: number
  created_at: string
  statuses: Status[]
}

export interface SpaceTree extends Space {
  lists: List[]
}

/** 0 = sin prioridad, 1 = urgente, 2 = alta, 3 = normal, 4 = baja */
export type Priority = 0 | 1 | 2 | 3 | 4

export interface Task {
  id: number
  list_id: number
  list_name: string
  parent_id: number | null
  status_id: number
  status_name: string
  status_color: string
  is_done: boolean
  title: string
  description: string
  priority: Priority
  due_date: string | null
  tags: string[]
  position: number
  subtask_count: number
  created_at: string
  updated_at: string
}

export interface Comment {
  id: number
  task_id: number
  author: string
  body: string
  created_at: string
}

export interface TaskDetail extends Task {
  subtasks: Task[]
  comments: Comment[]
  statuses: Status[]
}

export interface TaskFilter {
  list_id?: number
  space_id?: number
  status_id?: number
  parent_id?: number
  top_level?: boolean
  q?: string
  include_done?: boolean
  limit?: number
}

export interface NewTask {
  list_id?: number
  parent_id?: number
  title: string
  description?: string
  status_id?: number
  priority?: Priority
  due_date?: string
  tags?: string[]
}

export interface TaskPatch {
  title?: string
  description?: string
  status_id?: number
  priority?: Priority
  /** `null` borra la fecha. */
  due_date?: string | null
  tags?: string[]
  position?: number
  list_id?: number
  /** `null` convierte la subtarea en tarea principal. */
  parent_id?: number | null
}
