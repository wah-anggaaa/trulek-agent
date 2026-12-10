import { useState } from 'react'
import { Check, MessageSquare, Plus, RefreshCw, X } from 'lucide-react'
import { messages } from '../../i18n/messages'
import { validSessionTitle, type Locale, type Project } from '../../lib/contracts'
import type { SessionsState } from './useSessions'

export function SessionList({
  state,
  locale,
  scopeLabel,
  project,
  projectless,
  onScopeChange,
  unavailable,
  onSelect,
}: {
  state: SessionsState
  locale: Locale
  scopeLabel: string
  project: Project | null
  projectless: boolean
  onScopeChange: (value: boolean) => void
  unavailable: boolean
  onSelect: () => void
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
      {project ? (
        <label className="session-scope">
          {t.sessionScope}
          <select
            aria-label={t.sessionScope}
            value={projectless ? 'none' : 'project'}
            onChange={(event) => onScopeChange(event.target.value === 'none')}
          >
            <option value="project">{project.name}</option>
            <option value="none">{t.noProject}</option>
          </select>
        </label>
      ) : (
        <p className="session-scope">
          {t.sessionScope} {scopeLabel}
        </p>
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
        {state.rows.map((session) => (
          <button
            className="session-row"
            key={session.id}
            aria-current={state.selected?.id === session.id ? 'true' : undefined}
            title={session.title}
            onClick={() => {
              onSelect()
              void state.select(session)
            }}
          >
            <MessageSquare size={14} />
            <span>{session.title}</span>
          </button>
        ))}
        {state.listBusy && <p>{t.loading}</p>}
        {!state.listBusy && !state.rows.length && !state.error && (
          <p>{unavailable ? t.error_unavailable : t.noSessions}</p>
        )}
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
export function SessionHistory({ state, locale }: { state: SessionsState; locale: Locale }) {
  const t = messages[locale]
  if (!state.selected) return null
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
      {!state.historyBusy && !state.historyError && !state.turns.length && (
        <div className="empty-session">
          <MessageSquare size={28} strokeWidth={1.2} />
          <h2>{t.emptySession}</h2>
          <p>{t.emptySessionNote}</p>
        </div>
      )}
      {state.turns.map((turn) => {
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
            <div className="history-turn-meta">
              <span>#{turn.ordinal}</span>
              <span>{label}</span>
            </div>
            <h2>{t.userMessage}</h2>
            <pre>{turn.userText}</pre>
            {turn.assistantText && (
              <>
                <h2>{t.assistantMessage}</h2>
                <pre>{turn.assistantText}</pre>
              </>
            )}
            {turn.state !== 'completed' && <p>{t.historyError}</p>}
          </article>
        )
      })}
      {state.historyBusy && <p role="status">{t.loading}</p>}
      {state.historyError && (
        <p role="alert" className="settings-error">
          {t[`error_${state.historyError}`]}
        </p>
      )}
      {state.hasMoreTurns && !state.historyLimited && (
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
