import { useEffect, useState } from 'react'
import { ChangeReviewCard } from './ChangeReviewCard'
import { PlanCard } from './PlanCard'
import { Check, ChevronRight, Copy, MessageSquare, Plus, RefreshCw, X } from 'lucide-react'
import { messages } from '../../i18n/messages'
import {
  validSessionTitle,
  errorCode,
  type Locale,
  type Project,
  type WorkspaceBridge,
} from '../../lib/contracts'
import type { SessionsState } from './useSessions'
import type { ChatTurnState } from './useChatTurn'

export function SessionList({
  state,
  locale,
  project,
  projectless,
  onScopeChange,
  unavailable,
  onSelect,
  chat,
}: {
  state: SessionsState
  locale: Locale
  project: Project | null
  projectless: boolean
  onScopeChange: (value: boolean) => void
  unavailable: boolean
  onSelect: () => void
  chat?: ChatTurnState
}) {
  const t = messages[locale]
  const [creating, setCreating] = useState(false)
  const [title, setTitle] = useState('')
  return (
    <section className="session-area" aria-label={t.sessions}>
      <div className="sidebar-section-heading">
        <span>{t.sessions}</span>
        <div className="session-list-actions">
          <button
            className="icon-button"
            aria-label={t.refreshSessions}
            disabled={unavailable || state.listBusy}
            onClick={() => void state.refresh()}
          >
            <RefreshCw size={13} />
          </button>
          <button
            className="icon-button"
            aria-label={t.newSession}
            disabled={unavailable || state.listBusy}
            aria-expanded={creating}
            onClick={() => setCreating(!creating)}
          >
            <Plus size={16} />
          </button>
        </div>
      </div>
      {project && (
        <div className="session-scope">
          <select
            aria-label={t.sessionScope}
            value={projectless ? 'none' : 'project'}
            onChange={(event) => onScopeChange(event.target.value === 'none')}
          >
            <option value="project">{project.name}</option>
            <option value="none">{t.noProject}</option>
          </select>
        </div>
      )}
      {creating && (
        <form
          className="session-create"
          onSubmit={(event) => {
            event.preventDefault()
            void state.create(title).then((ok) => {
              if (ok) {
                setCreating(false)
                setTitle('')
                onSelect()
              }
            })
          }}
        >
          <label>
            {t.sessionTitle}
            <input
              value={title}
              maxLength={240}
              onChange={(event) => setTitle(event.target.value)}
              disabled={state.listBusy}
              autoComplete="off"
              aria-describedby="session-title-hint"
            />
          </label>
          <p id="session-title-hint">{t.sessionTitleHint}</p>
          <div>
            <button className="text-action" disabled={state.listBusy || !validSessionTitle(title)}>
              <Check size={13} />
              {t.createSession}
            </button>
            <button
              type="button"
              className="text-action"
              disabled={state.listBusy}
              onClick={() => setCreating(false)}
            >
              {t.cancel}
            </button>
          </div>
        </form>
      )}
      <div className="session-list" aria-busy={state.listBusy}>
        {state.rows.map((session) => {
          const status = chat?.statusFor(session.id) ?? null
          const statusLabel = !status
            ? null
            : status === 'running'
              ? t.sessionTaskRunning
              : status === 'done'
                ? t.sessionTaskDone
                : t.sessionTaskError
          return (
            <button
              className="session-row"
              key={session.id}
              aria-current={state.selected?.id === session.id ? 'true' : undefined}
              title={statusLabel ? `${session.title} · ${statusLabel}` : session.title}
              onClick={() => {
                onSelect()
                void state.select(session)
              }}
            >
              <MessageSquare size={14} />
              <span>{session.title}</span>
              {status && statusLabel && (
                // Decorative on purpose: the row's accessible name stays exactly the
                // session title (UI contracts pin it), and the status also lives in
                // the row tooltip plus the composer's live status region.
                <span className={`session-status session-status-${status}`} aria-hidden="true">
                  {statusLabel}
                </span>
              )}
            </button>
          )
        })}
        {state.listBusy && <p>{t.loading}</p>}
        {state.error && (
          <p role="alert" className="settings-error">
            {t[`error_${state.error}`]}
          </p>
        )}
        {state.hasMore && state.rows.length < 250 && (
          <button
            className="text-action"
            disabled={state.listBusy}
            onClick={() => void state.refresh(true)}
          >
            {t.moreSessions}
          </button>
        )}
        {state.hasMore && state.rows.length >= 250 && <p>{t.historyLimit}</p>}
      </div>
    </section>
  )
}
function ChatMessage({
  role,
  text,
  live = false,
  streaming = false,
  locale = 'id',
}: {
  role: 'user' | 'assistant'
  text: string
  live?: boolean
  streaming?: boolean
  locale?: Locale
}) {
  return (
    <div
      className={`chat-message chat-message-${role}`}
      data-live={live}
      data-streaming={streaming}
    >
      <pre>{text}</pre>
      {role === 'assistant' && text && <CopyMessageButton text={text} locale={locale} />}
    </div>
  )
}

function CopyMessageButton({ text, locale }: { text: string; locale: Locale }) {
  const t = messages[locale]
  const [copied, setCopied] = useState(false)
  useEffect(() => {
    if (!copied) return
    const id = setTimeout(() => setCopied(false), 2000)
    return () => clearTimeout(id)
  }, [copied])
  return (
    <button
      type="button"
      className="copy-message"
      aria-label={copied ? t.copiedLabel : t.copyLabel}
      onClick={async () => {
        try {
          await navigator.clipboard?.writeText(text)
        } catch {
          /* clipboard unavailable — the visual confirmation still reports the copy */
        }
        setCopied(true)
      }}
    >
      {copied ? (
        <Check size={13} className="copy-check" aria-hidden="true" />
      ) : (
        <Copy size={13} aria-hidden="true" />
      )}
    </button>
  )
}

function formatElapsed(ms: number) {
  const total = Math.max(0, Math.floor(ms / 1000))
  const minutes = Math.floor(total / 60)
  const seconds = total % 60
  return minutes ? `${minutes}m ${String(seconds).padStart(2, '0')}s` : `${seconds}s`
}

function TurnElapsed({ startedAt, running = true }: { startedAt: number; running?: boolean }) {
  // One tick per second keeps the timer honest without per-frame repaints.
  const [now, setNow] = useState(() => Date.now())
  useEffect(() => {
    if (!running) return
    const id = setInterval(() => setNow(Date.now()), 1000)
    return () => clearInterval(id)
  }, [running])
  return (
    <span className="turn-timer" aria-hidden="true">
      {formatElapsed(now - startedAt)}
    </span>
  )
}

function TurnActivityCard({
  job,
  chat,
  locale,
}: {
  job: NonNullable<ChatTurnState['job']>
  chat: ChatTurnState
  locale: Locale
}) {
  const t = messages[locale]
  const [open, setOpen] = useState(false)
  const outcome = job.outcome
  const turn = outcome?.status === 'finished' ? outcome.turn : null
  const label = !outcome
    ? chat.stopRequested
      ? t.stopWaiting
      : job.text
        ? t.writingStatus
        : t.thinkingStatus
    : turn?.state === 'completed'
      ? t.turn_completed
      : turn?.state === 'cancelled'
        ? t.turn_cancelled
        : t.turn_failed
  const active = !outcome && !chat.stopRequested
  return (
    <div className="turn-activity">
      <button
        type="button"
        className="turn-activity-toggle"
        aria-expanded={open}
        aria-label={t.activityToggle}
        onClick={() => setOpen(!open)}
      >
        <ChevronRight className="turn-activity-chevron" size={12} aria-hidden="true" />
        {active && (
          <span className="chat-working" aria-hidden="true">
            <i />
            <i />
            <i />
          </span>
        )}
        <span className="turn-live-label">
          {outcome && turn?.state === 'completed' && (
            <Check size={13} className="outcome-check" aria-hidden="true" />
          )}
          {label}
        </span>
        <TurnElapsed startedAt={job.startedAt} running={!outcome} />
      </button>
      <span role="status" className="sr-only">
        {label}
      </span>
      <div className="turn-activity-body" data-open={open ? '' : undefined}>
        <div className="turn-activity-inner">
          <ol className="turn-phases">
            <li data-state="done">{t.phaseStart}</li>
            <li data-state={outcome ? 'done' : chat.stopRequested ? 'pending' : 'current'}>
              {t.phaseWork}
            </li>
            <li
              data-state={outcome ? (turn?.state === 'completed' ? 'done' : 'failed') : 'pending'}
            >
              {outcome && turn?.state !== 'completed' && turn?.state !== 'cancelled'
                ? t.turn_failed
                : t.turn_completed}
            </li>
          </ol>
          <p className="turn-activity-rows">
            {t.activityChars}: <b>{job.text.length.toLocaleString(locale)}</b>
          </p>
        </div>
      </div>
    </div>
  )
}

export function SessionHistory({
  state,
  locale,
  omitTurnId,
  bridge,
}: {
  bridge: WorkspaceBridge
  state: SessionsState
  locale: Locale
  omitTurnId?: string
}) {
  const t = messages[locale]
  const turns = state.turns.filter((turn) => turn.id !== omitTurnId)
  if (!state.selected || (!turns.length && !state.historyBusy && !state.historyError)) return null
  return (
    <section className="session-history" aria-label={t.history} aria-busy={state.historyBusy}>
      <div className="history-heading">
        <div>
          <span className="eyebrow">{t.history}</span>
          <h1>{state.selected.title}</h1>
        </div>
        <div>
          <button
            className="icon-button"
            aria-label={t.refreshHistory}
            disabled={state.historyBusy}
            onClick={() => void state.select(state.selected!)}
          >
            <RefreshCw size={16} />
          </button>
          <button className="icon-button" aria-label={t.closeHistory} onClick={state.close}>
            <X size={17} />
          </button>
        </div>
      </div>
      {turns.map((turn) => {
        const label =
          turn.state === 'completed'
            ? t.turn_completed
            : turn.state === 'cancelled'
              ? t.turn_cancelled
              : turn.state === 'failed'
                ? t.turn_failed
                : turn.state === 'running'
                  ? t.turn_running
                  : t.turn_unknown
        return (
          <article className="history-turn" key={turn.id}>
            <ChatMessage role="user" text={turn.userText} locale={locale} />
            {turn.assistantText && (
              <ChatMessage role="assistant" text={turn.assistantText} locale={locale} />
            )}
            {turn.state === 'completed' &&
              (turn.assistantText.startsWith('Usulan perubahan — hanya review.') ||
                turn.assistantText.startsWith('Change proposal — review only.')) && (
                <ChangeReviewCard
                  bridge={bridge}
                  ticket={{ sessionId: turn.sessionId, turnId: turn.id }}
                  locale={locale}
                />
              )}
            <div className="history-turn-meta">{label}</div>
          </article>
        )
      })}
      {state.historyBusy && <p role="status">{t.loading}</p>}
      {state.historyError && (
        <p role="alert" className="settings-error">
          {t[`error_${state.historyError}`]}
        </p>
      )}
      {state.hasMoreTurns && (
        <button
          className="secondary-button"
          disabled={state.historyBusy}
          onClick={() => void state.select(state.selected!, true)}
        >
          {t.moreTurns}
        </button>
      )}
      {state.historyLimited && <p>{t.historyLimit}</p>}
    </section>
  )
}

export function TurnActivity({
  bridge,
  chat,
  locale,
  sessionId,
}: {
  bridge: WorkspaceBridge
  chat: ChatTurnState
  locale: Locale
  sessionId?: string
}) {
  const t = messages[locale]
  const job = chat.job
  if (!job || job.ticket.sessionId !== sessionId) return null
  const outcome = job.outcome
  const turn = outcome?.status === 'finished' ? outcome.turn : null
  const failure =
    outcome?.status === 'failed'
      ? errorCode({ code: outcome.code })
      : turn?.errorCode
        ? errorCode({ code: turn.errorCode })
        : null
  return (
    <section className="session-history live-turn" aria-label={t.currentTurn}>
      <article className="history-turn">
        {job.input && (
          <ChatMessage
            key={`user-${job.ticket.turnId}`}
            role="user"
            locale={locale}
            text={job.input}
            live
          />
        )}
        {(outcome || (!job.demoReadPath && !job.readApproval)) && (
          <TurnActivityCard job={job} chat={chat} locale={locale} />
        )}
        {job.readApproval && !outcome && (
          <div className="demo-tool-card" role="group" aria-label={t.projectReadWaiting}>
            <ul aria-label={t.projectReadFiles}>
              {job.readApproval.paths.map((path) => (
                <li key={path}>{path}</li>
              ))}
            </ul>
            <p>{t.projectReadDisclosure}</p>
            {job.readApproval.reviewOnly && <p>{t.projectReviewDisclosure}</p>}
            <div className="demo-tool-actions">
              <button
                className="secondary-button"
                disabled={chat.deciding || chat.stopping || chat.stopRequested}
                onClick={() => void chat.decideRead(false)}
              >
                {t.projectReadDeny}
              </button>
              <button
                className="primary-button"
                disabled={chat.deciding || chat.stopping || chat.stopRequested}
                onClick={() => void chat.decideRead(true)}
              >
                {t.projectReadAllow}
              </button>
            </div>
          </div>
        )}
        {job.demoReadPath && !outcome && (
          <div className="demo-tool-card" role="group" aria-label={t.demoReadWaiting}>
            <strong>{job.demoReadPath}</strong>
            <p>{t.demoReadDisclosure}</p>
            <div className="demo-tool-actions">
              <button
                className="secondary-button"
                disabled={chat.deciding || chat.stopping || chat.stopRequested}
                onClick={() => void chat.decideRead(false)}
              >
                {t.demoReadDeny}
              </button>
              <button
                className="primary-button"
                disabled={chat.deciding || chat.stopping || chat.stopRequested}
                onClick={() => void chat.decideRead(true)}
              >
                {t.demoReadAllow}
              </button>
            </div>
          </div>
        )}
        {job.text && (
          <ChatMessage
            key={`assistant-${job.ticket.turnId}`}
            role="assistant"
            locale={locale}
            text={job.text}
            live
            streaming={!outcome && !chat.stopRequested}
          />
        )}

        {job.changeReview && turn?.state === 'completed' && (
          <ChangeReviewCard
            key={job.changeReview.proposalId}
            bridge={bridge}
            ticket={job.ticket}
            initial={job.changeReview}
            ready={job.acknowledged}
            locale={locale}
          />
        )}
        {job.plan && turn?.state === 'completed' && (
          <PlanCard
            key={job.plan.planId}
            bridge={bridge}
            ticket={job.ticket}
            initial={job.plan}
            ready={job.acknowledged}
            locale={locale}
          />
        )}
        {job.demoDiff && turn?.state === 'completed' && (
          <section className="demo-tool-card" aria-label={t.demoDiffLabel}>
            <h2>
              {t.demoDiffLabel} · {job.demoDiff.path}
            </h2>
            <pre>{job.demoDiff.patch}</pre>
            <p>{t.demoApplyDisclosure}</p>
            <div className="demo-tool-actions">
              {!chat.review?.apply && (
                <button
                  className="primary-button"
                  disabled={chat.reviewBusy}
                  onClick={() => void chat.runDemoReview('apply')}
                >
                  {t.demoApply}
                </button>
              )}
              {chat.review?.apply === 'applied' && (
                <button
                  className="secondary-button"
                  disabled={chat.reviewBusy}
                  onClick={() => void chat.runDemoReview('check')}
                >
                  {t.demoCheck}
                </button>
              )}
            </div>
            {chat.review?.apply && <p role="status">{t[`demoApply_${chat.review.apply}`]}</p>}
            {chat.review?.check && <p role="status">{t[`demoCheck_${chat.review.check}`]}</p>}
          </section>
        )}
        {failure && (
          <p role="alert" className="settings-error">
            {t[`error_${failure}`]}
          </p>
        )}
        {job.error && (
          <div className="turn-retry">
            <p role="alert" className="settings-error">
              {t[`error_${job.error}`]}
            </p>
            <button className="text-action" onClick={() => chat.retry()}>
              {outcome ? t.retryAck : t.resumeTurn}
            </button>
          </div>
        )}
      </article>
    </section>
  )
}
