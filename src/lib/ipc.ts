import { invoke, isTauri } from '@tauri-apps/api/core'
import type {
  DirectoryListing,
  ChangeReview,
  ChangePreflight,
  ApplyRequest,
  ApplyResult,
  ActivityEntry,
  AuditEntry,
  CheckpointSnapshot,
  CommandRuleSet,
  PendingCommand,
  TurnPlan,
  ShellSettings,
  TerminalInfo,
  TerminalPoll,
  ProjectChanges,
  Locale,
  MemoryFile,
  Project,
  Snapshot,
  TextFile,
  WorkspaceBridge,
  ProviderStatus,
  CredentialPolicy,
  Session,
  Turn,
  TurnTicket,
  TurnPoll,
  WorktreeInfo,
} from './contracts'

const nativeBridge: WorkspaceBridge = {
  environment: 'native',
  getActivity: () => invoke<ActivityEntry[]>('get_activity'),
  clearActivity: () => invoke<void>('clear_activity'),
  terminalStart: (projectId, selection, cols, rows, confirmed) =>
    invoke<TerminalInfo>('terminal_start', { projectId, selection, cols, rows, confirmed }),
  terminalList: () => invoke<TerminalInfo[]>('terminal_list'),
  terminalPoll: (id, cursor) => invoke<TerminalPoll>('terminal_poll', { id, cursor }),
  terminalInput: (id, data) => invoke<void>('terminal_input', { id, data }),
  terminalResize: (id, cols, rows) => invoke<void>('terminal_resize', { id, cols, rows }),
  terminalClose: (id) => invoke<void>('terminal_close', { id }),
  projectChanges: (projectId) => invoke<ProjectChanges>('project_changes', { projectId }),
  openProjectPreview: (projectId, port) =>
    invoke<void>('open_project_preview', { projectId, port }),
  shellSettings: () => invoke<ShellSettings>('shell_settings'),
  setShellPreferences: (preferences) =>
    invoke<ShellSettings>('set_shell_preferences', { preferences }),
  pickShellExecutable: () => invoke<string | null>('pick_shell_executable'),
  snapshot: () => invoke<Snapshot>('snapshot'),
  pickWorkspace: () => invoke<Project | null>('pick_workspace'),
  activateRecent: (id) => invoke<Project>('activate_recent', { id }),
  listDirectory: (projectId, path) =>
    invoke<DirectoryListing>('list_directory', { projectId, path }),
  readText: (projectId, path) => invoke<TextFile>('read_text', { projectId, path }),
  setLocale: (locale: Locale) => invoke<void>('set_locale', { locale }),
  credentialPolicy: () => invoke<CredentialPolicy>('credential_policy'),
  replaceProviderKey: (preset, key, custom) =>
    invoke<void>('replace_provider_key', { preset, key, ...(custom ? { custom } : {}) }),
  deleteProviderKey: (preset, custom) =>
    invoke<void>('delete_provider_key', { preset, ...(custom ? { custom } : {}) }),
  fetchModels: (preset, custom) =>
    invoke<string[]>('fetch_provider_models', { preset, ...(custom ? { custom } : {}) }),
  providerStatus: () => invoke<ProviderStatus>('provider_status'),
  setProviderConfig: (config) => invoke<void>('set_provider_config', config),
  clearProviderConfig: () => invoke<void>('clear_provider_config'),
  createSession: (input) => invoke<Session>('create_session', input),
  listSessions: (projectId, offset) => invoke<Session[]>('list_sessions', { projectId, offset }),
  listTurns: (sessionId, afterOrdinal) => invoke<Turn[]>('list_turns', { sessionId, afterOrdinal }),
  startTurn: (
    sessionId,
    text,
    projectFile,
    requestProjectRead,
    requestChangeReview,
    requestPlan,
    memory,
  ) =>
    invoke<TurnTicket>('start_turn', {
      sessionId,
      text,
      ...(projectFile ? { projectFile } : {}),
      ...(requestProjectRead ? { requestProjectRead: true } : {}),
      ...(requestChangeReview ? { requestChangeReview: true } : {}),
      ...(requestPlan ? { requestPlan: true } : {}),
      ...(memory ? { memory } : {}),
    }),
  decidePlan: (ticket, approve) => invoke<TurnPlan>('decide_plan', { ...ticket, approve }),
  decideProjectRead: (ticket, requestId, approve) =>
    invoke<void>('decide_project_read', { ...ticket, requestId, approve }),
  preflightChangeReview: (ticket, proposalId) =>
    invoke<ChangePreflight>('preflight_change_review', { ...ticket, proposalId }),
  getChangeReview: (ticket) => invoke<ChangeReview | null>('get_change_review', ticket),
  decideChangeReview: (ticket, proposalId, accept) =>
    invoke<ChangeReview>('decide_change_review', { ...ticket, proposalId, accept }),
  requestChangeApply: (ticket, proposalId) =>
    invoke<ApplyRequest>('request_change_apply', { ...ticket, proposalId }),
  decideChangeApply: (request, approve) =>
    invoke<ApplyResult>('decide_change_apply', { request, approve }),
  pollTurn: (ticket) => invoke<TurnPoll>('poll_turn', ticket),
  stopTurn: (ticket) => invoke<boolean>('stop_turn', ticket),
  acknowledgeTurn: (ticket) => invoke<void>('acknowledge_turn', ticket),
  commandPending: () => invoke<PendingCommand[]>('command_pending'),
  commandDecide: (requestId, approve) => invoke<void>('command_decide', { requestId, approve }),
  auditEntries: (limit) => invoke<AuditEntry[]>('audit_entries', { limit }),
  exportAuditLog: () => invoke<string | null>('export_audit_log'),
  commandRules: (scope) => invoke<CommandRuleSet>('command_rules', { scope }),
  saveCommandRules: (scope, rules) => invoke<void>('save_command_rules', { scope, rules }),
  checkpointList: (projectId) => invoke<CheckpointSnapshot[]>('checkpoint_list', { projectId }),
  checkpointRestore: (projectId, snapshotId) =>
    invoke<string[]>('checkpoint_restore', { projectId, snapshotId }),
  memoryLoad: (projectId) => invoke<MemoryFile | null>('memory_load', { projectId }),
  memorySave: (projectId, content) => invoke<void>('memory_save', { projectId, content }),
  gitBranch: (projectId, name) => invoke<void>('git_branch', { projectId, name }),
  gitCommit: (projectId, message) => invoke<string>('git_commit', { projectId, message }),
  gitPush: (projectId) => invoke<void>('git_push', { projectId }),
  prCreate: (projectId, title, body, base) =>
    invoke<string>('pr_create', { projectId, title, body, base }),
  worktreeAdd: (projectId, name) => invoke<WorktreeInfo>('worktree_add', { projectId, name }),
  worktreeList: (projectId) => invoke<WorktreeInfo[]>('worktree_list', { projectId }),
  worktreeOpen: (projectId, name) => invoke<Project>('worktree_open', { projectId, name }),
  worktreeRemove: (projectId, name) => invoke<void>('worktree_remove', { projectId, name }),
  pendingTurns: () => invoke<TurnTicket[]>('pending_turns'),
}
const unavailable = async (): Promise<never> => {
  throw { code: 'unavailable' }
}
export async function createBridge(): Promise<WorkspaceBridge> {
  if (isTauri()) return nativeBridge
  // Explicitly opt-in, development-only. Production never fabricates native success.
  if (import.meta.env.DEV && import.meta.env.VITE_ENABLE_PREVIEW_FIXTURES === '1') {
    const { createPreviewBridge } = await import('./preview')
    return createPreviewBridge(
      import.meta.env.VITE_PREVIEW_FILE_CHAT === '1' ||
        new URLSearchParams(window.location.search).get('demo') === 'file-chat',
    )
  }
  return {
    environment: 'unavailable',
    getActivity: unavailable,
    clearActivity: unavailable,
    terminalStart: unavailable,
    terminalList: unavailable,
    terminalPoll: unavailable,
    terminalInput: unavailable,
    terminalResize: unavailable,
    terminalClose: unavailable,
    projectChanges: unavailable,
    openProjectPreview: unavailable,
    shellSettings: unavailable,
    setShellPreferences: unavailable,
    pickShellExecutable: unavailable,
    snapshot: async () => ({ locale: 'id', projects: [], lastProjectId: null }),
    pickWorkspace: unavailable,
    activateRecent: unavailable,
    listDirectory: unavailable,
    readText: unavailable,
    setLocale: unavailable,
    credentialPolicy: unavailable,
    replaceProviderKey: unavailable,
    deleteProviderKey: unavailable,
    fetchModels: unavailable,
    providerStatus: unavailable,
    setProviderConfig: unavailable,
    clearProviderConfig: unavailable,
    createSession: unavailable,
    listSessions: unavailable,
    listTurns: unavailable,
    startTurn: unavailable,
    pollTurn: unavailable,
    stopTurn: unavailable,
    acknowledgeTurn: unavailable,
    pendingTurns: unavailable,
  }
}
