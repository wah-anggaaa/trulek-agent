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
  | 'invalid_request'
  | 'invalid_state'
  | 'backend_closed'
  | 'backend_failed'
  | 'provider_unavailable'
export type Project = { id: string; name: string; path: string }
export type Snapshot = { locale: Locale; projects: Project[]; lastProjectId: string | null }
export type Entry = { name: string; path: string; kind: 'directory' | 'file' | 'blocked' }
export type TextFile = { path: string; content: string; bytes: number }
export type ProviderPreset = 'open_ai' | 'deep_seek'
export type ProviderConfig = { preset: ProviderPreset; model: string }
// Metadata / backend construction policy only. This never certifies keychain or network readiness.
export type ProviderStatus = {
  config: ProviderConfig | null
  liveEnabled: boolean
  blocked: boolean
  closed: boolean
  recoveredTurns: number
  pendingTickets: number
}
export type Session = {
  id: string
  projectId: string | null
  title: string
  locale: string
  backend: string
  accessMode: string
}
export type Turn = {
  id: string
  sessionId: string
  ordinal: number
  state: string
  userText: string
  assistantText: string
  errorCode: string | null
}
export type NewSession = {
  projectId: string | null
  title: string
  locale: Locale
  accessMode: 'read_only'
}
export function validModel(model: string): boolean {
  return (
    model.length <= 128 && /^[A-Za-z0-9][A-Za-z0-9_.:/-]*$/.test(model) && !model.includes('://')
  )
}
export function validSessionTitle(title: string): boolean {
  return title.trim().length > 0 && [...title.trim()].length <= 120 && !/\p{Cc}/u.test(title)
}
export interface WorkspaceBridge {
  readonly environment: 'native' | 'fixture' | 'unavailable'
  snapshot(): Promise<Snapshot>
  pickWorkspace(): Promise<Project | null>
  activateRecent(id: string): Promise<Project>
  listDirectory(projectId: string, path: string): Promise<Entry[]>
  readText(projectId: string, path: string): Promise<TextFile>
  setLocale(locale: Locale): Promise<void>
  providerStatus(): Promise<ProviderStatus>
  setProviderConfig(config: ProviderConfig): Promise<void>
  clearProviderConfig(): Promise<void>
  createSession(input: NewSession): Promise<Session>
  listSessions(projectId: string | null, offset: number): Promise<Session[]>
  listTurns(sessionId: string, afterOrdinal: number): Promise<Turn[]>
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
  'invalid_request',
  'invalid_state',
  'backend_closed',
  'backend_failed',
  'provider_unavailable',
]
