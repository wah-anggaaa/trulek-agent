import { expect, test, type Page } from '@playwright/test'
import AxeBuilder from '@axe-core/playwright'
import { mkdir } from 'node:fs/promises'
import path from 'node:path'

async function evidence(page: Page, name: string) {
  if (!process.env.EVIDENCE_DIR) return
  await mkdir(process.env.EVIDENCE_DIR, { recursive: true })
  await page.screenshot({
    path: path.join(process.env.EVIDENCE_DIR, `2026-12-09_tahap-01_${name}_rev-04.png`),
    fullPage: true,
  })
}
async function openSample(page: Page) {
  await page.getByRole('button', { name: 'Buka folder proyek' }).click()
  await page.getByRole('button', { name: 'Buka loka-site (contoh)', exact: true }).click()
  await expect(page.getByRole('button', { name: 'README.md', exact: true })).toBeVisible()
}
test('preview is explicit; keyboard opens sample dialog; cancel leaves workspace unchanged', async ({
  page,
}) => {
  await page.goto('/')
  await expect(page.getByText('PREVIEW WEB', { exact: true })).toBeVisible()
  await expect(page.getByText(/Data contoh di memori/)).toBeVisible()
  await evidence(page, 'workspace_web-preview_id_empty')
  await expect(page.locator('.main-scroll')).toBeEmpty()
  const open = page.getByRole('button', { name: 'Buka folder proyek' })
  await open.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).not.toBeVisible()
  await expect(open).toBeFocused()
  await openSample(page)
  await page.getByRole('button', { name: 'Buka folder', exact: true }).click()
  await page.getByRole('button', { name: 'Batal', exact: true }).click()
  await expect(page.locator('.context-eyebrow')).toHaveText('loka-site')
})
test('browse nested directories, filter, read and report binary error', async ({ page }) => {
  await page.goto('/')
  await openSample(page)
  await page.getByRole('button', { name: 'src', exact: true }).click()
  await expect(page.getByRole('button', { name: 'App.tsx', exact: true })).toBeVisible()
  await page.getByRole('button', { name: 'App.tsx', exact: true }).click()
  await expect(page.locator('.code-content')).toContainText('export function App()')
  await page.getByRole('button', { name: 'Direktori induk' }).click()
  await page.getByRole('textbox', { name: 'Filter berkas di direktori ini' }).fill('readme')
  await expect(page.getByRole('button', { name: 'src', exact: true })).not.toBeVisible()
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await expect(page.locator('.code-content')).toContainText('# Loka')
  await page.getByRole('textbox', { name: 'Filter berkas di direktori ini' }).clear()
  await evidence(page, 'workspace_web-preview_id_reader')
  await page.getByRole('button', { name: 'studio.png', exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('Berkas biner')
  await expect(page.locator('.code-content')).not.toBeVisible()
  await evidence(page, 'workspace_web-preview_id_error')
  await page.getByRole('button', { name: 'Tutup pesan kesalahan' }).click()
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await page.getByRole('button', { name: 'Ciutkan navigasi' }).click()
  await page.setViewportSize({ width: 1000, height: 760 })
  await evidence(page, 'workspace_web-preview_id_collapsed')
  await expect(page.getByRole('button', { name: 'README.md', exact: true })).toBeVisible()
})
for (const locale of ['id', 'en'] as const) {
  test(`accessibility: ${locale}, empty + reader, no remote runtime requests`, async ({ page }) => {
    const remote: string[] = []
    page.on('request', (request) => {
      if (!new URL(request.url()).hostname.match(/^(127\.0\.0\.1|localhost)$/))
        remote.push(request.url())
    })
    await page.goto('/')
    if (locale === 'en') await page.getByRole('combobox').selectOption('en')
    await expect(page.locator('html')).toHaveAttribute('lang', locale)
    await page.evaluate(() => document.fonts.ready)
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (locale === 'en') await evidence(page, 'workspace_web-preview_en_empty')
    if (locale === 'en') await page.getByRole('combobox').selectOption('id')
    await openSample(page)
    await page.getByRole('button', { name: 'README.md', exact: true }).click()
    if (locale === 'en') await page.getByRole('combobox').selectOption('en')
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (locale === 'en') await evidence(page, 'workspace_web-preview_en_reader')
    expect(remote).toEqual([])
  })
}

test('reference shell keeps an editable local draft and disabled send at desktop sizes', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1568, height: 890 })
  await page.goto('/')
  const draft = page.getByRole('textbox', { name: 'Draf pesan' })
  await expect(page.locator('.main-scroll')).toBeEmpty()
  await expect(page.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Terminal', exact: true })).toBeDisabled()
  await expect(page.locator('.files-panel')).not.toBeVisible()
  await evidence(page, 'chat-shell_web-preview_id_reference-size')
  await draft.fill('Tinjau struktur proyek ini.')
  await draft.press('Enter')
  await expect(draft).toHaveValue('Tinjau struktur proyek ini.\n')
  await expect(page.locator('.main-scroll')).toBeEmpty()
  await page.getByRole('combobox').selectOption('en')
  await expect(page.getByRole('textbox', { name: 'Message draft' })).toHaveValue(
    'Tinjau struktur proyek ini.\n',
  )
  await expect(page.getByRole('button', { name: 'Send message' })).toBeDisabled()
  await page.setViewportSize({ width: 900, height: 640 })
  const box = await page.locator('.composer-box').boundingBox()
  expect(box).not.toBeNull()
  expect(box!.x).toBeGreaterThanOrEqual(0)
  expect(box!.x + box!.width).toBeLessThanOrEqual(900)
  expect(box!.y + box!.height).toBeLessThanOrEqual(640)
  await expect(page.getByRole('textbox', { name: 'Message draft' })).toBeVisible()
  await evidence(page, 'chat-shell_web-preview_en_draft-compact')
})
