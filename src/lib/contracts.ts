export type Locale = 'id' | 'en'
export type CredentialPolicy = {
  enabled: boolean
  maxBytes: number
  backend:
    'windows_credential_manager' | 'linux_review_required' | 'linux_secret_service' | 'unavailable'
}
export function validCredential(key: string, maxBytes = 2560): boolean {
  return key.length > 0 && key.length <= Math.min(maxBytes, 2560) && /^[\x21-\x7e]+$/.test(key)
}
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
  | 'file_changed'
  | 'unsupported_metadata'
  | 'project_file_too_large'
  | 'backend_closed'
  | 'backend_failed'
  | 'provider_unavailable'
  | 'provider_auth'
  | 'provider_rate_limit'
  | 'provider_io'
  | 'provider_protocol'
  | 'timeout'
  | 'cancelled'
  | 'output_limit'
  | 'backend_cleanup_failed'
  | 'credential_invalid'
  | 'credential_unavailable'
  | 'credential_locked'
  | 'credential_denied'
  | 'git_required'
  | 'git_failed'
  | 'gh_required'
  | 'credential_storage'
  | 'credential_corrupt'
  | 'credential_origin_mismatch'
  | 'credential_revoked'
export type Project = { id: string; name: string; path: string }
export type Snapshot = { locale: Locale; projects: Project[]; lastProjectId: string | null }
export type DirectoryListing = { entries: Entry[]; truncated: boolean; skippedEntries: number }
export type Entry = { name: string; path: string; kind: 'directory' | 'file' | 'blocked' }
export type TextFile = { path: string; content: string; bytes: number }
export const PROVIDERS = [
  { id: 'open_ai', label: 'OpenAI', baseUrl: 'https://api.openai.com/v1' },
  { id: 'anthropic', label: 'Anthropic (Claude)', baseUrl: 'https://api.anthropic.com/v1' },
  {
    id: 'gemini',
    label: 'Google Gemini',
    baseUrl: 'https://generativelanguage.googleapis.com/v1beta',
  },
  { id: 'deep_seek', label: 'DeepSeek', baseUrl: 'https://api.deepseek.com/v1' },
  { id: 'open_router', label: 'OpenRouter', baseUrl: 'https://openrouter.ai/api/v1' },
  { id: 'x_ai', label: 'xAI (Grok)', baseUrl: 'https://api.x.ai/v1' },
  { id: 'groq', label: 'Groq', baseUrl: 'https://api.groq.com/openai/v1' },
  { id: 'mistral', label: 'Mistral AI', baseUrl: 'https://api.mistral.ai/v1' },
  { id: 'custom', label: 'Custom · OpenAI Compatible', baseUrl: '' },
] as const
export type ProviderPreset = (typeof PROVIDERS)[number]['id']
export type CustomProviderConfig = { name: string; baseUrl: string }
export function providerLabel(preset: ProviderPreset, custom?: CustomProviderConfig) {
  return preset === 'custom'
    ? custom?.name || 'Custom'
    : PROVIDERS.find((p) => p.id === preset)?.label || preset
}
export function providerBase(preset: ProviderPreset, custom?: CustomProviderConfig) {
  return preset === 'custom'
    ? custom?.baseUrl || ''
    : PROVIDERS.find((p) => p.id === preset)?.baseUrl || ''
}
export function validCustom(custom: CustomProviderConfig | undefined): boolean {
  if (
    !custom ||
    !custom.name.trim() ||
    [...custom.name.trim()].length > 60 ||
    /\p{Cc}/u.test(custom.name) ||
    custom.baseUrl.length > 512 ||
    /[^\x21-\x7e]|[%\\?#@]/.test(custom.baseUrl)
  )
    return false
  try {
    const u = new URL(custom.baseUrl),
      host = u.hostname
    return (
      u.protocol === 'https:' &&
      !u.username &&
      !u.password &&
      host.includes('.') &&
      !host.endsWith('.') &&
      !/\.(localhost|local|internal)$/.test(host) &&
      !/^[0-9.]+$/.test(host) &&
      !host.includes(':') &&
      /^[a-z0-9.-]+$/i.test(host) &&
      u.port !== '0' &&
      /^[a-z0-9/_.~-]*$/i.test(u.pathname)
    )
  } catch {
    return false
  }
}

export type ProviderConfig = {
  preset: ProviderPreset
  model: string
  custom?: CustomProviderConfig
}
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
export type ReviewedProjectFile = { projectId: string; path: string; content: string }
export type TurnTicket = { sessionId: string; turnId: string }
export type TurnEvent = TurnTicket & {
  sequence: number
  kind:
    | { type: 'turn_started' }
    | { type: 'text_delta'; text: string }
    | { type: 'turn_completed' }
    | { type: 'turn_cancelled' }
    | { type: 'turn_failed'; code: string }
}
export type Completion = { status: 'finished'; turn: Turn } | { status: 'failed'; code: string }
export type DemoApplyResult = 'applied' | 'stale' | 'unavailable'
export type DemoCheckResult = 'passed' | 'failed' | 'unavailable'
export type DemoDiff = { path: string; patch: string }
export type ReadApproval = {
  requestId: string
  projectId: string
  paths: string[]
  reviewOnly?: boolean
}
export type ChangeReview = {
  proposalId: string
  sessionId: string
  turnId: string
  projectId: string
  path: string
  before: string
  after: string
  status: 'pending' | 'accepted' | 'rejected'
}
export type PlanStep = {
  id: string
  text: string
  path: string | null
  state: 'pending' | 'active' | 'done' | 'failed'
}
export type TurnPlan = {
  planId: string
  sessionId: string
  turnId: string
  steps: PlanStep[]
  status: 'proposed' | 'approved' | 'rejected' | 'executing' | 'completed'
}
export function validPlan(value: unknown, ticket: TurnTicket): value is TurnPlan {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  if (
    !['planId', 'sessionId', 'turnId'].every(
      (key) =>
        typeof row[key] === 'string' &&
        (row[key] as string).length > 0 &&
        (row[key] as string).length <= 64,
    )
  )
    return false
  if (row.sessionId !== ticket.sessionId || row.turnId !== ticket.turnId) return false
  if (
    !['proposed', 'approved', 'rejected', 'executing', 'completed'].includes(row.status as string)
  )
    return false
  if (!Array.isArray(row.steps) || row.steps.length < 1 || row.steps.length > 16) return false
  return (row.steps as unknown[]).every((step) => {
    if (!step || typeof step !== 'object') return false
    const entry = step as Record<string, unknown>
    return (
      typeof entry.id === 'string' &&
      entry.id.length > 0 &&
      entry.id.length <= 64 &&
      typeof entry.text === 'string' &&
      entry.text.length > 0 &&
      new TextEncoder().encode(entry.text as string).length <= 512 &&
      (entry.path === null ||
        (typeof entry.path === 'string' && (entry.path as string).length <= 4096)) &&
      ['pending', 'active', 'done', 'failed'].includes(entry.state as string)
    )
  })
}
export function validChangeReview(value: unknown, ticket: TurnTicket): value is ChangeReview {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  return (
    ['proposalId', 'sessionId', 'turnId', 'projectId'].every(
      (key) =>
        typeof row[key] === 'string' &&
        (row[key] as string).length > 0 &&
        (row[key] as string).length <= 64,
    ) &&
    row.sessionId === ticket.sessionId &&
    row.turnId === ticket.turnId &&
    typeof row.path === 'string' &&
    row.path.length > 0 &&
    row.path.length <= 4096 &&
    typeof row.before === 'string' &&
    typeof row.after === 'string' &&
    row.before.length > 0 &&
    row.before !== row.after &&
    new TextEncoder().encode(row.before + row.after).length <= 8192 &&
    ['pending', 'accepted', 'rejected'].includes(row.status as string)
  )
}
/** Point-in-time read-only observation. Never an Apply token. */
export type ChangePreflight = Pick<
  ChangeReview,
  'proposalId' | 'sessionId' | 'turnId' | 'projectId' | 'path'
> & {
  currentBytes: number
  proposedBytes: number
}
export type ApplyRequest = Pick<
  ChangeReview,
  'proposalId' | 'sessionId' | 'turnId' | 'projectId' | 'path'
> & { requestId: string }
export function validApplyRequest(value: unknown, review: ChangeReview): value is ApplyRequest {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  return (
    ['requestId', 'proposalId', 'sessionId', 'turnId', 'projectId'].every(
      (key) =>
        typeof row[key] === 'string' &&
        (row[key] as string).length > 0 &&
        (row[key] as string).length <= 64,
    ) &&
    row.proposalId === review.proposalId &&
    row.sessionId === review.sessionId &&
    row.turnId === review.turnId &&
    row.projectId === review.projectId &&
    row.path === review.path
  )
}
export type ApplyResult = ApplyRequest & { applied: boolean }
export function validApplyResult(value: unknown, request: ApplyRequest): value is ApplyResult {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  return (
    ['requestId', 'proposalId', 'sessionId', 'turnId', 'projectId', 'path'].every(
      (key) => row[key] === request[key as keyof ApplyRequest],
    ) && typeof row.applied === 'boolean'
  )
}
export function validChangePreflight(
  value: unknown,
  review: ChangeReview,
): value is ChangePreflight {
  if (!value || typeof value !== 'object') return false
  const row = value as Record<string, unknown>
  return (
    ['proposalId', 'sessionId', 'turnId', 'projectId', 'path'].every(
      (key) => row[key] === review[key as keyof ChangeReview],
    ) &&
    ['currentBytes', 'proposedBytes'].every(
      (key) =>
        Number.isInteger(row[key]) && (row[key] as number) >= 0 && (row[key] as number) <= 16384,
    )
  )
}
export type TurnPoll = {
  changeReview?: ChangeReview
  readApproval?: ReadApproval
  plan?: TurnPlan
  events: TurnEvent[]
  outcome: Completion | null
  demoReadPath?: string
  demoDiff?: DemoDiff
}
export function validInput(text: string): boolean {
  return (
    text.trim().length > 0 &&
    !text.includes('\0') &&
    new TextEncoder().encode(text).length <= 65_536
  )
}
// Backend policy permits an ATTEMPT, not a claim that a key/model/network is verified.
export function allowsAttempt(status: ProviderStatus | null): boolean {
  return (
    !!status?.liveEnabled &&
    !!status.config &&
    !status.blocked &&
    !status.closed &&
    status.pendingTickets < 4
  )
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
export type ShellChoice =
  'auto' | 'pwsh' | 'powershell' | 'cmd' | 'git_bash' | 'bash' | 'zsh' | 'sh' | 'custom'
export type ShellDialect = 'powershell' | 'cmd' | 'posix'
export type ShellSelection = { shell: ShellChoice; path?: string; dialect?: ShellDialect }
export type ShellPreferences = { terminal: ShellSelection; agent: ShellSelection }
export type ShellSettings = {
  preferences: ShellPreferences
  options: { shell: ShellChoice; label: string; path: string | null }[]
  terminal: { path: string | null; dialect: ShellDialect | null }
  agent: { path: string | null; dialect: ShellDialect | null }
}
export type TerminalInfo = {
  id: string
  projectId: string
  cwd: string
  shell: string
  exitCode: number | null
}
export type TerminalPoll = {
  bytes: number[]
  cursor: number
  truncated: boolean
  exitCode: number | null
  done: boolean
}
export type ProjectChanges = { status: string; diff: string; diffUnavailable: boolean }
export type ActivityEntry = { id: string; timeMs: number; operation: string; ok: boolean }
export type CheckpointSnapshot = { id: string; label: string; timeMs: number }
export type MemoryFile = { path: string; content: string }
export type WorktreeInfo = { name: string; path: string; branch: string; head: string }
export type DiffComment = {
  id: string
  diffLine: number
  path: string | null
  line: number | null
  source: string
  text: string
}
export type CommandRule = {
  id: string
  action: 'command' | 'write'
  pattern: string
  decision: 'allow' | 'ask' | 'deny'
}
export type CommandRuleSet = { rules: CommandRule[] }
export type PendingCommand = {
  id: string
  terminalId: string
  command: string
  ruleId: string | null
}
export type AuditEntry = {
  seq: number
  timeMs: number
  actor: 'user' | 'agent'
  action: 'command' | 'write' | 'read' | 'approval'
  target: string
  decision: 'allow' | 'ask' | 'deny'
  ruleId: string | null
  ok: boolean
}
export interface WorkspaceBridge {
  getActivity(): Promise<ActivityEntry[]>
  clearActivity(): Promise<void>
  readonly fileChatDemo?: boolean
  decideDemoRead?(ticket: TurnTicket, approve: boolean): Promise<boolean>
  applyDemoDiff?(ticket: TurnTicket): Promise<DemoApplyResult>
  checkDemoDiff?(ticket: TurnTicket): Promise<DemoCheckResult>
  readonly environment: 'native' | 'fixture' | 'unavailable'
  terminalStart(
    projectId: string,
    selection: ShellSelection | null,
    cols: number,
    rows: number,
    confirmed: boolean,
  ): Promise<TerminalInfo>
  terminalList(): Promise<TerminalInfo[]>
  terminalPoll(id: string, cursor: number): Promise<TerminalPoll>
  terminalInput(id: string, data: string): Promise<void>
  terminalResize(id: string, cols: number, rows: number): Promise<void>
  terminalClose(id: string): Promise<void>
  projectChanges(projectId: string): Promise<ProjectChanges>
  openProjectPreview(projectId: string, port: number): Promise<void>
  shellSettings(): Promise<ShellSettings>
  setShellPreferences(preferences: ShellPreferences): Promise<ShellSettings>
  pickShellExecutable(): Promise<string | null>
  snapshot(): Promise<Snapshot>
  pickWorkspace(): Promise<Project | null>
  activateRecent(id: string): Promise<Project>
  listDirectory(projectId: string, path: string): Promise<DirectoryListing>
  readText(projectId: string, path: string): Promise<TextFile>
  setLocale(locale: Locale): Promise<void>
  credentialPolicy(): Promise<CredentialPolicy>
  replaceProviderKey(
    preset: ProviderPreset,
    key: string,
    custom?: CustomProviderConfig,
  ): Promise<void>
  deleteProviderKey(preset: ProviderPreset, custom?: CustomProviderConfig): Promise<void>
  fetchModels(preset: ProviderPreset, custom?: CustomProviderConfig): Promise<string[]>
  providerStatus(): Promise<ProviderStatus>
  setProviderConfig(config: ProviderConfig): Promise<void>
  clearProviderConfig(): Promise<void>
  createSession(input: NewSession): Promise<Session>
  listSessions(projectId: string | null, offset: number): Promise<Session[]>
  listTurns(sessionId: string, afterOrdinal: number): Promise<Turn[]>
  startTurn(
    sessionId: string,
    text: string,
    projectFile?: ReviewedProjectFile,
    requestProjectRead?: boolean,
    requestChangeReview?: boolean,
    requestPlan?: boolean,
    memory?: string,
  ): Promise<TurnTicket>
  decidePlan?(ticket: TurnTicket, approve: boolean): Promise<TurnPlan>
  decideProjectRead?(ticket: TurnTicket, requestId: string, approve: boolean): Promise<void>
  preflightChangeReview?(ticket: TurnTicket, proposalId: string): Promise<ChangePreflight>
  getChangeReview?(ticket: TurnTicket): Promise<ChangeReview | null>
  decideChangeReview?(
    ticket: TurnTicket,
    proposalId: string,
    accept: boolean,
  ): Promise<ChangeReview>
  requestChangeApply?(ticket: TurnTicket, proposalId: string): Promise<ApplyRequest>
  decideChangeApply?(request: ApplyRequest, approve: boolean): Promise<ApplyResult>
  pollTurn(ticket: TurnTicket): Promise<TurnPoll>
  stopTurn(ticket: TurnTicket): Promise<boolean>
  acknowledgeTurn(ticket: TurnTicket): Promise<void>
  commandPending?(): Promise<PendingCommand[]>
  commandDecide?(requestId: string, approve: boolean): Promise<void>
  auditEntries?(limit: number): Promise<AuditEntry[]>
  exportAuditLog?(): Promise<string | null>
  commandRules?(scope: string | null): Promise<CommandRuleSet>
  saveCommandRules?(scope: string | null, rules: CommandRuleSet): Promise<void>
  checkpointList?(projectId: string): Promise<CheckpointSnapshot[]>
  checkpointRestore?(projectId: string, snapshotId: string): Promise<string[]>
  memoryLoad?(projectId: string): Promise<MemoryFile | null>
  memorySave?(projectId: string, content: string): Promise<void>
  gitBranch?(projectId: string, name: string): Promise<void>
  gitCommit?(projectId: string, message: string): Promise<string>
  gitPush?(projectId: string): Promise<void>
  prCreate?(projectId: string, title: string, body: string, base: string): Promise<string>
  worktreeAdd?(projectId: string, name: string): Promise<WorktreeInfo>
  worktreeList?(projectId: string): Promise<WorktreeInfo[]>
  worktreeOpen?(projectId: string, name: string): Promise<Project>
  worktreeRemove?(projectId: string, name: string): Promise<void>
  pendingTurns(): Promise<TurnTicket[]>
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
  'file_changed',
  'unsupported_metadata',
  'project_file_too_large',
  'backend_closed',
  'backend_failed',
  'provider_unavailable',
  'provider_auth',
  'provider_rate_limit',
  'provider_io',
  'provider_protocol',
  'timeout',
  'cancelled',
  'output_limit',
  'backend_cleanup_failed',
  'credential_invalid',
  'credential_unavailable',
  'credential_locked',
  'credential_denied',
  'credential_storage',
  'credential_corrupt',
  'credential_origin_mismatch',
  'credential_revoked',
  'git_required',
  'git_failed',
  'gh_required',
]
