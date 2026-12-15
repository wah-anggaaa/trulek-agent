import { render, screen, waitFor } from '@testing-library/react'
import userEvent from '@testing-library/user-event'
import { describe, expect, it, vi } from 'vitest'
import { createPreviewBridge } from '../../lib/preview'
import type { TurnPlan, TurnTicket } from '../../lib/contracts'
import { PlanCard } from './PlanCard'

const ticket: TurnTicket = { sessionId: 's1', turnId: 't1' }

const plan: TurnPlan = {
  planId: 'plan-1',
  sessionId: 's1',
  turnId: 't1',
  status: 'proposed',
  steps: [
    { id: 'a', text: 'Baca konfigurasi proyek', path: 'config.json', state: 'pending' },
    { id: 'b', text: 'Tambah fungsi pembantu', path: 'src/helper.ts', state: 'pending' },
    { id: 'c', text: 'Jalankan pemeriksaan', path: null, state: 'pending' },
  ],
}

const executed: TurnPlan = {
  ...plan,
  status: 'completed',
  steps: plan.steps.map((step) => ({ ...step, state: 'done' as const })),
}

function bridge() {
  return {
    ...createPreviewBridge(),
    environment: 'native' as const,
    decidePlan: vi.fn().mockResolvedValue(executed),
  }
}

describe('plan card (injected IPC, not native planner)', () => {
  it('renders the plan as a checklist and executes only after approval', async () => {
    const api = bridge()
    const user = userEvent.setup()
    render(<PlanCard bridge={api} ticket={ticket} initial={plan} ready locale="en" />)
    const boxes = screen.getAllByRole('checkbox')
    expect(boxes).toHaveLength(3)
    expect(boxes.every((box) => !(box as HTMLInputElement).checked)).toBe(true)
    expect(screen.getByText('Baca konfigurasi proyek')).toBeVisible()
    expect(screen.getByText('src/helper.ts')).toBeVisible()
    expect(api.decidePlan).not.toHaveBeenCalled()
    await user.click(screen.getByRole('button', { name: 'Approve plan' }))
    await waitFor(() => expect(api.decidePlan).toHaveBeenCalledWith(ticket, true))
    expect(api.decidePlan).toHaveBeenCalledTimes(1)
    await screen.findByText('Plan approved; execution ran.')
    const done = screen.getAllByRole('checkbox')
    expect(done.every((box) => (box as HTMLInputElement).checked)).toBe(true)
    expect(screen.getByRole('button', { name: 'Approve plan' })).toBeDisabled()
  })

  it('stays inert until ready and maps decision failures to an alert', async () => {
    const api = bridge()
    api.decidePlan.mockRejectedValue({ code: 'invalid_state' })
    const user = userEvent.setup()
    render(<PlanCard bridge={api} ticket={ticket} initial={plan} ready={false} locale="en" />)
    expect(screen.getByRole('button', { name: 'Approve plan' })).toBeDisabled()
    render(<PlanCard bridge={api} ticket={ticket} initial={plan} ready locale="en" />)
    await user.click(screen.getAllByRole('button', { name: 'Approve plan' })[1])
    expect(await screen.findByRole('alert')).toHaveTextContent(
      'Data state changed. Refresh before trying again.',
    )
  })
})
