export type Locale = 'id' | 'en'
export type ErrorCode =
  | 'invalid_path'
  | 'outside_workspace'
  | 'not_found'
  | 'permission_denied'
  | 'not_directory'
  | 'not_file'
  | 'too_large'
  | 'binary_file'
  | 'too_many_entries'
  | 'unsupported_name'
  | 'storage'
  | 'io'
  | 'unavailable'
  | 'busy'
export type Project = { id: string; name: string; path: string }
export type Snapshot = { locale: Locale; projects: Project[]; lastProjectId: string | null }
export type Entry = { name: string; path: string; kind: 'directory' | 'file' | 'blocked' }
export type TextFile = { path: string; content: string; bytes: number }
export interface WorkspaceBridge {
  readonly environment: 'native' | 'fixture' | 'unavailable'
  snapshot(): Promise<Snapshot>
  pickWorkspace(): Promise<Project | null>
  activateRecent(id: string): Promise<Project>
  listDirectory(projectId: string, path: string): Promise<Entry[]>
  readText(projectId: string, path: string): Promise<TextFile>
  setLocale(locale: Locale): Promise<void>
}
export function errorCode(error: unknown): ErrorCode {
  const code = typeof error === 'object' && error !== null && 'code' in error ? error.code : null
  return typeof code === 'string' && ERROR_CODES.includes(code as ErrorCode)
    ? (code as ErrorCode)
    : 'io'
}
const ERROR_CODES: ErrorCode[] = [
  'invalid_path',
  'outside_workspace',
  'not_found',
  'permission_denied',
  'not_directory',
  'not_file',
  'too_large',
  'binary_file',
  'too_many_entries',
  'unsupported_name',
  'storage',
  'io',
  'unavailable',
  'busy',
]
