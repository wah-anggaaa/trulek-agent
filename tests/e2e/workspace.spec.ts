import { expect, test, type Page } from '@playwright/test'
import AxeBuilder from '@axe-core/playwright'
import { mkdir } from 'node:fs/promises'
import path from 'node:path'

// Screenshot naming convention: `YYYY-MM-DD — Area — Kondisi — Bahasa — Mode.png`.
const screenshotTitles: Record<string, string> = {
  'workspace_web-preview_id_empty': 'Workspace — Tampilan Awal — ID',
  'workspace_web-preview_id_reader': 'Workspace — Pembaca Berkas — ID',
  'workspace_web-preview_id_error': 'Workspace — Pesan Kesalahan — ID',
  'workspace_web-preview_id_collapsed': 'Workspace — Pembaca Berkas Ringkas — ID',
  'workspace_web-preview_en_empty': 'Workspace — Tampilan Awal — EN',
  'workspace_web-preview_en_reader': 'Workspace — Pembaca Berkas — EN',
  'chat-shell_web-preview_id_reference-size': 'Chat — Tampilan Awal — ID',
  'chat-shell_web-preview_en_draft-compact': 'Chat — Draf Ringkas — EN',
  'floating-panels_both-open_compact': 'Panel — Proyek dan Konteks Terbuka — ID',
  'panel_mid-close': 'Panel — Posisi Menutup — ID',
  footer_unified_compact: 'Panel — Footer Menyatu Ringkas — ID',
  footer_unified_reader: 'Panel — Footer Menyatu dengan Berkas — ID',
  settings_id: 'Pengaturan — Dialog Melayang — ID',
  settings_en: 'Pengaturan — Dialog Melayang — EN',
  sidebar_footer_compact: 'Sidebar — Footer Ringkas — ID',
  sidebar_footer: 'Sidebar — Footer — ID',
  provider_model_saved_en: 'Pengaturan — Provider dan Model Tersimpan — EN',
  native_off_id: 'Pengaturan — Koneksi Native Tidak Aktif — ID',
  project_sessions_id: 'Sesi — Daftar Sesi Lokal Proyek — ID',
  demo_streaming_id: 'Demo — Respons Mengalir — ID',
  demo_read_approval_id: 'Demo — Persetujuan Baca — ID',
  attachment_composer_id: 'Chat — Lampiran di Composer — ID',
  e1_command_approval_id: 'E1 — Persetujuan Perintah — ID',
  e1_audit_panel_id: 'E1 — Log Audit — ID',
  e1_permissions_id: 'E1 — Aturan Izin — ID',
  e1_apply_denied_id: 'E1 — Apply Ditolak Aturan — ID',
}
async function evidence(page: Page, name: string) {
  if (!process.env.EVIDENCE_DIR) return
  await mkdir(process.env.EVIDENCE_DIR, { recursive: true })
  const date = new Date().toISOString().slice(0, 10)
  await page.screenshot({
    path: path.join(
      process.env.EVIDENCE_DIR,
      `${date} — ${screenshotTitles[name] ?? name} — Preview Web.png`,
    ),
    fullPage: true,
  })
}
// The logo runs continuously. Wait for finite UI motion without pausing it.
async function waitForFiniteMotion(page: Page) {
  await page.waitForFunction(() =>
    document
      .getAnimations()
      .every(
        (animation) =>
          animation.playState !== 'running' ||
          animation.effect?.getComputedTiming().endTime === Infinity,
      ),
  )
}
async function maxPixelDelta(page: Page, first: Buffer, second: Buffer) {
  if (first.equals(second)) return 0
  const comparison = await page.evaluate(
    async ([left, right]) => {
      async function decode(base64: string) {
        const image = new Image()
        image.src = `data:image/png;base64,${base64}`
        await image.decode()
        const canvas = document.createElement('canvas')
        canvas.width = image.width
        canvas.height = image.height
        const ctx = canvas.getContext('2d')!
        ctx.drawImage(image, 0, 0)
        return ctx.getImageData(0, 0, image.width, image.height)
      }
      const [a, b] = await Promise.all([decode(left), decode(right)])
      if (a.width !== b.width || a.height !== b.height) return { max: 255, sizeMismatch: true }
      let max = 0
      const bounds = { left: a.width, top: a.height, right: -1, bottom: -1, pixels: 0 }
      for (let i = 0; i < a.data.length; i += 4) {
        const delta = Math.max(...[0, 1, 2, 3].map((c) => Math.abs(a.data[i + c] - b.data[i + c])))
        max = Math.max(max, delta)
        if (delta > 5) {
          const x = (i / 4) % a.width
          const y = Math.floor(i / 4 / a.width)
          bounds.left = Math.min(bounds.left, x)
          bounds.top = Math.min(bounds.top, y)
          bounds.right = Math.max(bounds.right, x)
          bounds.bottom = Math.max(bounds.bottom, y)
          bounds.pixels++
        }
      }
      return { max, bounds, width: a.width, height: a.height }
    },
    [first.toString('base64'), second.toString('base64')],
  )
  if (comparison.max > 5) console.log('Composer pixel comparison:', JSON.stringify(comparison))
  return comparison.max
}
async function selectLocale(page: Page, locale: 'id' | 'en') {
  await page.locator('.main-navigation [aria-controls="settings-dialog"]').click()
  await page
    .getByRole('dialog')
    .getByRole('combobox', { name: /^(Bahasa antarmuka|Interface language)$/ })
    .selectOption(locale)
  await page.keyboard.press('Escape')
  await waitForFiniteMotion(page)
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
  await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
  const open = page.getByRole('button', { name: 'Buka folder proyek' })
  await open.focus()
  await page.keyboard.press('Enter')
  await expect(page.getByRole('dialog')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).not.toBeVisible()
  await expect(open).toBeFocused()
  await openSample(page)
  await page.getByRole('button', { name: 'Pilih proyek', exact: true }).click()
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
  await page.getByRole('button', { name: 'Buka navigasi' }).click()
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
    if (locale === 'en') await selectLocale(page, 'en')
    await expect(page.locator('html')).toHaveAttribute('lang', locale)
    await page.evaluate(() => document.fonts.ready)
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (locale === 'en') await evidence(page, 'workspace_web-preview_en_empty')
    if (locale === 'en') await selectLocale(page, 'id')
    await openSample(page)
    await page.getByRole('button', { name: 'README.md', exact: true }).click()
    if (locale === 'en') await selectLocale(page, 'en')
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
  await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
  await expect(page.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
  await expect(page.getByRole('button', { name: 'Terminal', exact: true })).toBeEnabled()
  await expect(page.locator('.files-panel')).not.toBeVisible()
  await evidence(page, 'chat-shell_web-preview_id_reference-size')
  await draft.fill('Tinjau struktur proyek ini.')
  await draft.press('Enter')
  await expect(draft).toHaveValue('Tinjau struktur proyek ini.\n')
  await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
  await selectLocale(page, 'en')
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

test('floating panels reserve space, resize by pointer and keyboard, expand independently and preserve the draft', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto('/')
  const composer = page.locator('.composer-box')
  const draft = page.getByRole('textbox', { name: 'Draf pesan' })
  await draft.fill('Jangan hilangkan draf ini.')
  const initial = (await composer.boundingBox())!
  const left = page.locator('.left-toggle')
  await left.click()
  await expect(left).toHaveAttribute('aria-expanded', 'true')
  const right = page.locator('.right-toggle')
  await right.click()
  await expect(right).toHaveAttribute('aria-expanded', 'true')
  await waitForFiniteMotion(page)
  const handle = page.getByRole('separator', { name: 'Ukuran panel navigasi' })
  const old = Number(await handle.getAttribute('aria-valuenow'))
  const box = (await handle.boundingBox())!
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2)
  await page.mouse.down()
  await page.mouse.move(box.x + box.width / 2 + 48, box.y + box.height / 2, { steps: 8 })
  await page.mouse.up()
  await expect(handle).toHaveAttribute('aria-valuenow', String(old + 48))
  await handle.focus()
  await page.keyboard.press('Home')
  await expect(handle).toHaveAttribute('aria-valuenow', '180')
  await page.keyboard.press('Escape')
  await expect(left).toBeFocused()
  await expect(left).toHaveAttribute('aria-expanded', 'false')
  await expect(right).toHaveAttribute('aria-expanded', 'true')
  const rightHandle = page.getByRole('separator', { name: 'Ukuran panel konteks' })
  const rightWidth = Number(await rightHandle.getAttribute('aria-valuenow'))
  await rightHandle.focus()
  await page.keyboard.press('ArrowLeft')
  await expect(rightHandle).toHaveAttribute('aria-valuenow', String(rightWidth + 10))
  await page.keyboard.press('ArrowRight')
  await expect(rightHandle).toHaveAttribute('aria-valuenow', String(rightWidth))
  await expect(draft).toHaveValue('Jangan hilangkan draf ini.')
  await page.getByRole('button', { name: 'Buka navigasi', exact: true }).click()
  await page.getByRole('separator', { name: 'Ukuran panel navigasi' }).dblclick()
  await page.setViewportSize({ width: 900, height: 640 })
  const narrowLeft = page.getByRole('separator', { name: 'Ukuran panel navigasi' })
  const narrowRight = page.getByRole('separator', { name: 'Ukuran panel konteks' })
  // Wait for the React viewport clamp before taking a resize baseline.
  await expect
    .poll(
      async () =>
        Number(await narrowLeft.getAttribute('aria-valuenow')) +
        Number(await narrowRight.getAttribute('aria-valuenow')),
    )
    .toBeLessThanOrEqual(520)
  const beforeLeft = Number(await narrowLeft.getAttribute('aria-valuenow'))
  const beforeRight = Number(await narrowRight.getAttribute('aria-valuenow'))
  await narrowLeft.focus()
  await page.keyboard.press('ArrowLeft')
  await expect(narrowLeft).toHaveAttribute('aria-valuenow', String(beforeLeft - 10))
  await expect(narrowRight).toHaveAttribute('aria-valuenow', String(beforeRight))
  await page.keyboard.press('ArrowRight')
  await expect(narrowLeft).toHaveAttribute('aria-valuenow', String(beforeLeft))
  await expect(async () => {
    const l = (await page.locator('.sidebar').boundingBox())!
    const r = (await page.locator('.files-panel').boundingBox())!
    const c = (await composer.boundingBox())!
    expect(c.x).toBeGreaterThanOrEqual(l.x + l.width)
    expect(c.x + c.width).toBeLessThanOrEqual(r.x)
    expect(c.y + c.height).toBeLessThan(640)
    expect(c.width).toBeLessThan(initial.width)
  }).toPass()
  await expect(page.getByRole('tab', { name: /^Perubahan$/ })).toBeEnabled()
  expect(
    (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
      .violations,
  ).toEqual([])
  await evidence(page, 'floating-panels_both-open_compact')
})

test('reduced motion disables expansion; closing panels removes hidden controls from keyboard navigation', async ({
  page,
}) => {
  await page.emulateMedia({ reducedMotion: 'reduce' })
  await page.goto('/')
  const toggle = page.getByRole('button', { name: 'Buka panel berkas', exact: true })
  await toggle.click()
  expect(
    await page.locator('.files-panel').evaluate((el) => getComputedStyle(el).transitionDuration),
  ).toBe('0s')
  expect(
    await page.locator('.files-panel').evaluate((el) => getComputedStyle(el).animationName),
  ).toBe('none')
  await page.getByRole('button', { name: 'Tutup panel konteks' }).click()
  await expect(toggle).toBeFocused()
  await expect(page.locator('.files-panel')).toHaveAttribute('inert', '')
  await expect(page.locator('.files-panel')).not.toBeVisible()
})

test('headerless navigation, sidebar branding/settings and smooth icon-anchored expansion', async ({
  page,
}) => {
  await page.goto('/')
  await expect(page.locator('header')).toHaveCount(0)
  await expect(page.locator('main > .workspace-header > nav')).toBeVisible()
  await page.locator('.left-toggle').click()
  await expect(page.locator('.sidebar .brand')).toBeVisible()
  await expect(page.locator('.sidebar .brand-mark')).toHaveCount(1)
  await expect(page.locator('.sidebar select')).toHaveCount(0)
  await expect(page.locator('.sidebar-settings-action')).toHaveCount(0)
  await waitForFiniteMotion(page)
  await page.evaluate(() => {
    ;(document.querySelector('.left-toggle') as HTMLButtonElement).click()
  })
  await expect(page.locator('.sidebar')).toHaveAttribute('inert', '')
  const pose = await page.locator('.sidebar').evaluate((el) => {
    document
      .getAnimations()
      .filter((a) => a instanceof CSSTransition)
      .forEach((animation) => {
        animation.pause()
        animation.currentTime = 180
      })
    const style = getComputedStyle(el)
    const matrix = new DOMMatrix(style.transform)
    return {
      clip: style.clipPath,
      filter: style.filter,
      x: matrix.a,
      y: matrix.d,
      skewX: matrix.b,
      skewY: matrix.c,
    }
  })
  expect(pose.clip).toBe('none')
  expect(pose.filter).toBe('none')
  expect(pose.x).toBeGreaterThan(0.025)
  expect(pose.x).toBeLessThan(1)
  expect(pose.y).toBeGreaterThan(0.025)
  expect(pose.y).toBeLessThan(1)
  expect(pose.skewX).toBe(0)
  expect(pose.skewY).toBe(0)
  await evidence(page, 'panel_mid-close')
  await page.evaluate(() =>
    document
      .getAnimations()
      .filter((a) => a instanceof CSSTransition)
      .forEach((a) => a.finish()),
  )
  await expect(page.locator('.sidebar')).not.toBeVisible()
  // Reversing a transition must continue from its current pose, not snap to an endpoint.
  await page.locator('.left-toggle').click()
  await page.locator('.left-toggle').click()
  await page.locator('.left-toggle').click()
  await waitForFiniteMotion(page)
  expect(await page.locator('.sidebar').evaluate((el) => getComputedStyle(el).clipPath)).toBe(
    'none',
  )
  await expect(page.locator('.sidebar .brand')).toBeVisible()
})

for (const width of [900, 1100]) {
  test(`corner toggles and animated panels never paint over the composer at ${width}px`, async ({
    page,
  }) => {
    test.setTimeout(90_000)
    await page.setViewportSize({ width, height: width === 900 ? 640 : 720 })
    await page.goto('/')
    const composer = page.locator('.composer-box')
    await page.locator('.right-toggle').click()
    await waitForFiniteMotion(page)
    const toggles = await page.locator('.corner-toggle').evaluateAll((elements) =>
      elements.map((el) => {
        const r = el.getBoundingClientRect()
        return { x: r.x, y: r.y, width: r.width, height: r.height }
      }),
    )
    for (const selector of [
      '.left-toggle',
      '.left-toggle',
      '.left-toggle',
      '.right-toggle',
      '.right-toggle',
    ]) {
      await page.evaluate(async (selector) => {
        ;(document.querySelector(selector) as HTMLButtonElement).click()
        await new Promise(requestAnimationFrame)
        document
          .getAnimations()
          .filter((a) => a instanceof CSSTransition)
          .forEach((a) => {
            a.pause()
            a.currentTime = 0
          })
      }, selector)
      for (const ms of [40, 120, 220, 340, 439]) {
        await page.evaluate(
          (ms) =>
            document
              .getAnimations()
              .filter((a) => a instanceof CSSTransition)
              .forEach((a) => {
                a.currentTime = ms
              }),
          ms,
        )
        const actual = await composer.screenshot({ animations: 'allow', caret: 'hide' })
        const hidePanels = await page.addStyleTag({
          // Keep the neighboring compositor layers alive. Removing them with
          // visibility:hidden changes text rasterization in Chromium 159.
          // Alpha 0.001 contributes <1/255, below the unchanged 5/255 bound.
          content: '.floating-panel, .corner-toggle { opacity: 0.001 !important; }',
        })
        const unobstructed = await composer.screenshot({ animations: 'allow', caret: 'hide' })
        await hidePanels.evaluate((el) => el.parentNode?.removeChild(el))
        // Chromium can round gradient/AA colors differently when the adjacent
        // layers are hidden. Compare decoded pixels, allowing only 5/255 per channel.
        const delta = await maxPixelDelta(page, actual, unobstructed)
        if (delta > 5) {
          await test
            .info()
            .attach('composer-with-panels', { body: actual, contentType: 'image/png' })
          await test.info().attach('composer-without-panels', {
            body: unobstructed,
            contentType: 'image/png',
          })
        }
        expect(delta, `${selector} at ${ms}ms paints over the composer`).toBeLessThanOrEqual(5)
        const current = await page.locator('.corner-toggle').evaluateAll((elements) =>
          elements.map((el) => {
            const r = el.getBoundingClientRect()
            return { x: r.x, y: r.y, width: r.width, height: r.height }
          }),
        )
        expect(current).toEqual(toggles)
      }
      await page.evaluate(() =>
        document
          .getAnimations()
          .filter((a) => a instanceof CSSTransition)
          .forEach((a) => a.finish()),
      )
    }
    // Positive control: the same comparison must detect a genuine obstruction,
    // not merely become insensitive after stabilizing compositor layers.
    await composer.evaluate((el) => {
      const r = el.getBoundingClientRect()
      const obstruction = document.createElement('div')
      obstruction.className = 'corner-toggle'
      obstruction.style.cssText = `position:fixed;left:${r.left + 20}px;top:${r.top + 20}px;width:40px;height:40px;background:#ff00ff;z-index:2147483647;opacity:1;transform:none;`
      document.body.append(obstruction)
    })
    const obstructed = await composer.screenshot({ animations: 'allow', caret: 'hide' })
    await page.addStyleTag({
      content: '.floating-panel, .corner-toggle { opacity: 0.001 !important; }',
    })
    const reference = await composer.screenshot({ animations: 'allow', caret: 'hide' })
    expect(await maxPixelDelta(page, obstructed, reference)).toBeGreaterThan(5)
  })
}

test('each expansion is anchored to its icon and reverses without a pose jump', async ({
  page,
}) => {
  await page.goto('/')
  for (const [toggle, panel] of [
    ['.left-toggle', '.sidebar'],
    ['.right-toggle', '.files-panel'],
  ]) {
    await page.locator(toggle).click()
    await waitForFiniteMotion(page)
    const anchor = await page.locator(panel).evaluate((el) => {
      const rect = el.getBoundingClientRect()
      const [x, y] = getComputedStyle(el).transformOrigin.split(' ').map(Number.parseFloat)
      return { x: rect.x + x, y: rect.y + y }
    })
    const icon = (await page.locator(`${toggle} svg`).boundingBox())!
    expect(anchor.x).toBeCloseTo(icon.x + icon.width / 2, 0)
    expect(anchor.y).toBeCloseTo(icon.y + icon.height / 2, 0)
    await page.locator(toggle).click()
    await waitForFiniteMotion(page)
    const scales = await page.evaluate(
      async ({ toggle, panel }) => {
        const button = document.querySelector(toggle) as HTMLButtonElement
        const card = document.querySelector(panel)!
        button.click()
        await new Promise(requestAnimationFrame)
        document
          .getAnimations()
          .filter((a) => a instanceof CSSTransition)
          .forEach((a) => {
            a.pause()
            a.currentTime = 100
          })
        const before = new DOMMatrix(getComputedStyle(card).transform)
        button.click()
        const after = new DOMMatrix(getComputedStyle(card).transform)
        return { before: [before.a, before.d], after: [after.a, after.d] }
      },
      { toggle, panel },
    )
    expect(scales.before[0]).toBeGreaterThan(0.025)
    expect(scales.before[0]).toBeLessThan(1)
    expect(scales.after[0]).toBeCloseTo(scales.before[0], 4)
    expect(scales.after[1]).toBeCloseTo(scales.before[1], 4)
    await waitForFiniteMotion(page)
  }
})

for (const width of [900, 1568]) {
  test(`shared top inset and bottom baseline, flush footer icons and unboxed panel content at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 900 ? 640 : 940 })
    await page.goto('/')
    const left = page.locator('.left-toggle')
    const right = page.locator('.right-toggle')
    await expect(left.locator('span')).toHaveText('Proyek')
    await expect(right.locator('span')).toHaveText('Konteks')
    for (const toggle of [right, left, right, left, left, right]) {
      await toggle.click()
      await waitForFiniteMotion(page)
      await expect(page.locator('.chat-welcome-mark pre')).toHaveCSS(
        'animation-play-state',
        'running',
      )
      const leftOpen = (await left.getAttribute('aria-expanded')) === 'true'
      const rightOpen = (await right.getAttribute('aria-expanded')) === 'true'
      await expect(page.locator('.corner-toggle > span')).toHaveCount(leftOpen || rightOpen ? 0 : 2)
      const composer = (await page.locator('.composer-box').boundingBox())!
      for (const [selector, button, isOpen] of [
        ['.sidebar', left, leftOpen],
        ['.files-panel', right, rightOpen],
      ] as const) {
        if (!isOpen) continue
        const panel = (await page.locator(selector).boundingBox())!
        expect(panel.y).toBeCloseTo(14, 0)
        expect(panel.y + panel.height).toBeCloseTo(composer.y + composer.height, 0)
        const footer = (await page.locator(`${selector} .panel-footer`).boundingBox())!
        const icon = (await button.boundingBox())!
        expect(icon.x).toBeGreaterThanOrEqual(footer.x)
        expect(icon.x + icon.width).toBeLessThanOrEqual(footer.x + footer.width)
        expect(icon.y).toBeGreaterThanOrEqual(footer.y)
        expect(icon.y + icon.height).toBeLessThanOrEqual(footer.y + footer.height)
        expect(
          await button.evaluate((el) => {
            const s = getComputedStyle(el)
            return [s.borderWidth, s.backgroundColor, s.boxShadow]
          }),
        ).toEqual(['0px', 'rgba(0, 0, 0, 0)', 'none'])
      }
    }
    for (const selector of ['.sidebar-bottom', '.panel-footer']) {
      for (const element of await page.locator(selector).all()) {
        expect(
          await element.evaluate((el) => {
            const s = getComputedStyle(el)
            return [s.borderTopWidth, s.borderBottomWidth, s.backgroundColor, s.boxShadow]
          }),
        ).toEqual(['0px', '0px', 'rgba(0, 0, 0, 0)', 'none'])
      }
    }
    await openSample(page)
    await page.getByRole('button', { name: 'README.md', exact: true }).click()
    for (const selector of ['.project-row.selected', '.file-row.active', '.search-field']) {
      expect(
        await page.locator(selector).evaluate((el) => {
          const s = getComputedStyle(el)
          return [s.backgroundColor, s.borderTopWidth, s.borderRadius]
        }),
      ).toEqual(['rgba(0, 0, 0, 0)', '0px', '0px'])
    }
    await evidence(page, width === 900 ? 'footer_unified_compact' : 'footer_unified_reader')
  })
}

for (const width of [900, 1568]) {
  test(`settings floats above chat, traps focus, saves language and closes safely at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
    await page.goto('/')
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('Draf tidak boleh hilang')
    await page.locator('.left-toggle').click()
    await page.locator('.right-toggle').click()
    await waitForFiniteMotion(page)
    expect(
      await page.locator('.brand-mark').evaluate((el) => getComputedStyle(el).maskImage),
    ).toContain('/trulek-mark.svg')
    const logo = await page.request.get('/trulek-mark.svg')
    expect(await logo.text()).toContain('M 493 28 L 463 27')
    const before = await page.locator('main').boundingBox()
    const trigger = page.locator('.main-navigation [aria-controls="settings-dialog"]')
    await trigger.click()
    const modal = page.getByRole('dialog', { name: 'Pengaturan' })
    await expect(modal).toBeVisible()
    expect(await modal.evaluate((el) => el.matches(':modal'))).toBe(true)
    expect(await page.locator('main').boundingBox()).toEqual(before)
    await expect(modal.getByRole('button', { name: 'Tutup pengaturan' })).toBeFocused()
    for (let i = 0; i < 4; i++) {
      await page.keyboard.press('Tab')
      expect(await page.evaluate(() => !!document.activeElement?.closest('#settings-dialog'))).toBe(
        true,
      )
    }
    await modal.getByRole('button', { name: 'Tutup pengaturan' }).focus()
    await page.keyboard.press('Shift+Tab')
    // Backwards wrap lands on the dialog's last focusable: the notifications switch.
    await expect(
      modal.getByRole('switch', { name: /^(Notifikasi tugas|Task notifications)$/ }),
    ).toBeFocused()
    await page.locator('.left-toggle').evaluate((el: HTMLButtonElement) => el.focus())
    expect(await page.evaluate(() => !!document.activeElement?.closest('#settings-dialog'))).toBe(
      true,
    )
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (width === 900) await evidence(page, 'settings_id')
    await modal
      .getByRole('combobox', { name: /^(Bahasa antarmuka|Interface language)$/ })
      .selectOption('en')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en')
    await expect(page.getByRole('dialog', { name: 'Settings' })).toBeVisible()
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (width === 1568) await evidence(page, 'settings_en')
    await page.keyboard.press('Escape')
    await expect(page.getByRole('dialog')).not.toBeVisible()
    await expect(trigger).toBeFocused()
    await expect(page.getByRole('textbox', { name: 'Message draft' })).toHaveValue(
      'Draf tidak boleh hilang',
    )
    await expect(page.getByRole('button', { name: 'Send message' })).toBeDisabled()
    await trigger.click()
    await page.getByRole('button', { name: 'Close settings' }).click()
    await expect(trigger).toBeFocused()
    await page.emulateMedia({ reducedMotion: 'reduce' })
    await trigger.click()
    expect(
      await page.locator('#settings-dialog').evaluate((el) => getComputedStyle(el).animationName),
    ).toBe('none')
    await page.mouse.click(5, 5)
    await expect(page.getByRole('dialog')).not.toBeVisible()
    await expect(trigger).toBeFocused()
  })
}

for (const width of [900, 1568]) {
  test(`sidebar footer has no duplicate Settings or language controls at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
    await page.goto('/')
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('Draf sidebar')
    await page.locator('.left-toggle').click()
    await waitForFiniteMotion(page)
    await expect(page.locator('.sidebar select')).toHaveCount(0)
    await expect(page.locator('.sidebar-folder-action')).toHaveCount(0)
    await expect(page.locator('.sidebar [aria-controls="settings-dialog"]')).toHaveCount(0)
    await expect(page.locator('.navigation-footer')).toBeEmpty()
    const trigger = page.getByRole('button', { name: 'Pengaturan', exact: true })
    await expect(trigger).toHaveCount(1)
    await expect(trigger).toBeVisible()
    const row = (await page.locator('.navigation-footer').boundingBox())!
    const toggle = (await page.locator('.left-toggle').boundingBox())!
    expect(toggle.y).toBeGreaterThanOrEqual(row.y)
    expect(toggle.y + toggle.height).toBeLessThanOrEqual(row.y + row.height)
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    await evidence(page, width === 900 ? 'sidebar_footer_compact' : 'sidebar_footer')
    await trigger.click()
    await expect(page.getByRole('dialog', { name: 'Pengaturan' })).toBeVisible()
    await page
      .getByRole('dialog')
      .getByRole('combobox', { name: /^(Bahasa antarmuka|Interface language)$/ })
      .selectOption('en')
    await page.keyboard.press('Escape')
    const englishTrigger = page.getByRole('button', { name: 'Settings', exact: true })
    await expect(englishTrigger).toBeFocused()
    await expect(page.getByRole('textbox', { name: 'Message draft' })).toHaveValue('Draf sidebar')
    await page.locator('.left-toggle').click()
    await expect(page.locator('.sidebar')).toHaveAttribute('inert', '')
    await expect(
      page.locator('.main-navigation').getByRole('button', { name: 'Settings', exact: true }),
    ).toBeVisible()
  })
}

for (const width of [900, 1568]) {
  for (const locale of ['id', 'en'] as const) {
    test(`sectioned settings saves metadata honestly and remains accessible in ${locale} at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
      const remote: string[] = []
      page.on('request', (request) => {
        if (!['127.0.0.1', 'localhost'].includes(new URL(request.url()).hostname))
          remote.push(request.url())
      })
      await page.goto('/')
      if (locale === 'en') await selectLocale(page, 'en')
      const en = locale === 'en'
      await page
        .getByRole('textbox', { name: en ? 'Message draft' : 'Draf pesan' })
        .fill('Draft survives settings')
      const before = await page.locator('main').boundingBox()
      await page.locator('.main-navigation [aria-controls="settings-dialog"]').click()
      const modal = page.getByRole('dialog')
      const search = modal.getByRole('searchbox')
      await search.fill('zzzz')
      await expect(
        modal.getByText(en ? 'No matching sections.' : 'Tidak ada bagian yang cocok.'),
      ).toBeVisible()
      await search.clear()
      for (const name of [
        en ? 'General' : 'Umum',
        'Provider & Model',
        en ? 'Connection & Security' : 'Koneksi & Keamanan',
        en ? 'About TRULEK' : 'Tentang TRULEK',
      ]) {
        await modal.getByRole('button', { name, exact: true }).click()
        expect(
          (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
            .violations,
        ).toEqual([])
        expect(await modal.evaluate((el) => el.scrollWidth <= el.clientWidth)).toBe(true)
      }
      await modal.getByRole('button', { name: 'Provider & Model', exact: true }).click()
      const model = modal.getByRole('textbox', { name: en ? 'Model ID' : 'ID model' })
      await expect(model).toBeEnabled()
      await model.fill('https://invalid.example')
      const save = modal.getByRole('button', {
        name: en ? 'Save configuration' : 'Simpan konfigurasi',
        exact: true,
      })
      await expect(save).toBeDisabled()
      await modal.getByRole('combobox', { name: 'Provider', exact: true }).selectOption('deep_seek')
      await model.fill('deepseek-chat')
      await save.click()
      await expect(modal.getByRole('status')).toContainText(
        en ? 'The connection is untested.' : 'Koneksi belum diuji.',
      )
      await expect(model).toHaveValue('deepseek-chat')
      if (width === 1568 && en) await evidence(page, 'provider_model_saved_en')
      await model.fill('unsaved-model')
      await page.keyboard.press('Escape')
      expect(await page.locator('main').boundingBox()).toEqual(before)
      await page.locator('.model-option').click()
      await expect(model).toHaveValue('unsaved-model')
      await modal
        .getByRole('button', { name: en ? 'Discard changes' : 'Batalkan perubahan' })
        .click()
      await expect(model).toHaveValue('deepseek-chat')
      await modal
        .getByRole('button', { name: en ? 'Connection & Security' : 'Koneksi & Keamanan' })
        .click()
      await expect(
        modal.getByText(en ? 'Production transport disabled' : 'Transport produksi nonaktif', {
          exact: true,
        }),
      ).toBeVisible()
      await expect(modal.locator('input[type=password]')).toHaveCount(0)
      if (width === 900 && !en) await evidence(page, 'native_off_id')
      await modal.getByRole('button', { name: 'Provider & Model', exact: true }).click()
      await modal
        .getByRole('button', {
          name: en ? 'Clear configuration' : 'Hapus konfigurasi',
          exact: true,
        })
        .click()
      await expect(modal.getByRole('status')).toContainText(
        en ? 'Saved API keys are not deleted' : 'API key tersimpan tidak dihapus',
      )
      await expect(model).toHaveValue('')
      await page.keyboard.press('Escape')
      await expect(page.locator('.model-option')).toBeFocused()
      await expect(
        page.getByRole('button', { name: en ? 'Send message' : 'Kirim pesan' }),
      ).toBeDisabled()
      await expect(
        page.getByRole('textbox', { name: en ? 'Message draft' : 'Draf pesan' }),
      ).toHaveValue('Draft survives settings')
      expect(remote).toEqual([])
    })
  }
  test(`local sessions separate project scopes without fake replies at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
    await page.goto('/')
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('Unsent session draft')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Sesi baru', exact: true }).click()
    const title = page.getByRole('textbox', { name: 'Judul sesi' })
    await title.fill('Tanpa proyek pertama')
    await page.getByRole('button', { name: 'Buat sesi', exact: true }).click()
    await expect(
      page.getByRole('button', { name: 'Tanpa proyek pertama', exact: true }),
    ).toHaveAttribute('aria-current', 'true')
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await expect(page.locator('.history-turn')).toHaveCount(0)
    await openSample(page)
    await expect(page.locator('.session-row')).toHaveCount(0)
    await page.getByRole('button', { name: 'Sesi baru', exact: true }).click()
    await page.getByRole('textbox', { name: 'Judul sesi' }).fill('Tinjau struktur loka-site')
    await page.getByRole('button', { name: 'Buat sesi', exact: true }).click()
    await expect(
      page.getByRole('button', { name: 'Tinjau struktur loka-site', exact: true }),
    ).toHaveAttribute('aria-current', 'true')
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await expect(page.getByRole('textbox', { name: 'Draf pesan' })).toHaveValue(
      'Unsent session draft',
    )
    await expect(page.getByRole('button', { name: 'Kirim pesan' })).toBeDisabled()
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    if (width === 1568) await evidence(page, 'project_sessions_id')
    await page.getByRole('combobox', { name: 'Sesi untuk' }).selectOption('none')
    await expect(page.locator('.session-row')).toHaveText('Tanpa proyek pertama')
    await page.getByRole('button', { name: 'Tanpa proyek pertama', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await page.getByRole('button', { name: 'Tanpa proyek pertama', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await page.getByRole('combobox', { name: 'Sesi untuk' }).selectOption('project')
    await expect(page.locator('.session-row')).toHaveText('Tinjau struktur loka-site')
  })
}

// Browser-only injected native IPC contract. Not an installed Tauri app, provider
// request or live response; this test seam is never shipped in application code.
for (const width of [900, 1568]) {
  test(`injected IPC turn lifecycle: streaming, session isolation, Stop and safe retry at ${width}px`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
    await page.addInitScript(() => {
      const state = {
        starts: 0,
        polls: 0,
        acks: 0,
        stops: 0,
        active: false,
        complete: false,
        failPoll: true,
        emitted: false,
      }
      Reflect.set(window, 'turnContractTest', state)
      Reflect.set(window, 'isTauri', true)
      Reflect.set(window, '__TAURI_INTERNALS__', {
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          const ticket = { sessionId: 's1', turnId: 't1' }
          switch (command) {
            case 'snapshot':
              return { locale: 'id', projects: [], lastProjectId: null }
            case 'provider_status':
              return {
                config: { preset: 'open_ai', model: 'synthetic-contract-model' },
                liveEnabled: true,
                blocked: false,
                closed: false,
                pendingTickets: state.active ? 1 : 0,
                recoveredTurns: 0,
              }
            case 'pending_turns':
              return state.active ? [ticket] : []
            case 'list_sessions':
              return ['s1', 's2'].map((id, index) => ({
                id,
                title: index ? 'Empty contract session' : 'Contract session',
                projectId: null,
                locale: 'id',
                backend: 'text',
                accessMode: 'read_only',
              }))
            case 'list_turns':
              return []
            case 'start_turn': {
              if (args.sessionId !== 's1') throw { code: 'invalid_request' }
              state.starts++
              state.active = true
              return ticket
            }
            case 'stop_turn':
              state.stops++
              return true
            case 'poll_turn': {
              state.polls++
              if (state.failPoll) {
                state.failPoll = false
                throw { code: 'busy', message: 'RAW_CONTRACT_ERROR_MUST_NOT_RENDER' }
              }
              const events = state.emitted
                ? []
                : [
                    {
                      ...ticket,
                      sequence: 1,
                      kind: { type: 'text_delta', text: 'Synthetic contract partial' },
                    },
                    {
                      ...ticket,
                      sequence: 1,
                      kind: { type: 'text_delta', text: 'DUPLICATE_MUST_NOT_RENDER' },
                    },
                    {
                      sessionId: 's2',
                      turnId: 'foreign',
                      sequence: 99,
                      kind: { type: 'text_delta', text: 'FOREIGN_MUST_NOT_RENDER' },
                    },
                  ]
              state.emitted = true
              return {
                events,
                outcome: state.complete
                  ? {
                      status: 'finished',
                      turn: {
                        id: 't1',
                        sessionId: 's1',
                        ordinal: 1,
                        state: 'cancelled',
                        userText: 'Synthetic contract prompt',
                        assistantText: '<img src=x onerror=alert(1)> authoritative stored partial',
                        errorCode: 'cancelled',
                      },
                    }
                  : null,
              }
            }
            case 'acknowledge_turn':
              state.acks++
              state.active = false
              return
            default:
              throw { code: 'unavailable' }
          }
        },
      })
    })
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Contract session', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    const draft = page.getByRole('textbox', { name: 'Draf pesan' })
    await draft.fill('Synthetic contract prompt')
    await page.getByRole('button', { name: 'Kirim pesan' }).click()
    await expect(draft).toHaveValue('')
    await expect(page.getByRole('button', { name: 'Lanjutkan pemantauan' })).toBeVisible()
    await expect(page.locator('body')).not.toContainText('RAW_CONTRACT_ERROR_MUST_NOT_RENDER')
    await page.getByRole('button', { name: 'Empty contract session', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await expect(page.locator('.composer-error [role="alert"]')).toBeVisible()
    await page.getByRole('button', { name: 'Lanjutkan pemantauan' }).click()
    await page.getByRole('button', { name: 'Contract session', exact: true }).click()
    await expect(page.getByText('Synthetic contract partial', { exact: true })).toBeVisible()
    await expect(page.locator('body')).not.toContainText('DUPLICATE_MUST_NOT_RENDER')
    await expect(page.locator('body')).not.toContainText('FOREIGN_MUST_NOT_RENDER')
    await draft.fill('Keep next draft')
    await page.getByRole('button', { name: 'Empty contract session', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
    await expect(page.locator('#chat-availability')).toHaveText('Giliran sesi lain masih dipantau')
    await page.getByRole('button', { name: 'Contract session', exact: true }).click()
    await page.getByRole('button', { name: 'Hentikan respons' }).click()
    await expect(page.getByRole('button', { name: 'Hentikan respons' })).toBeVisible()
    await expect(page.locator('#chat-availability')).toHaveText(
      'Stop diminta; menunggu backend selesai',
    )
    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
    await page.evaluate(() => {
      Reflect.get(window, 'turnContractTest').complete = true
    })
    await expect(
      page.getByText('<img src=x onerror=alert(1)> authoritative stored partial', { exact: true }),
    ).toBeVisible()
    await expect(page.locator('.live-turn img')).toHaveCount(0)
    await expect(page.getByRole('button', { name: 'Hentikan respons' })).toHaveCount(0)
    await expect(draft).toHaveValue('Keep next draft')
    const counts = await page.evaluate(() => {
      const s = Reflect.get(window, 'turnContractTest')
      return { starts: s.starts, stops: s.stops, acks: s.acks }
    })
    expect(counts).toEqual({ starts: 1, stops: 1, acks: 1 })
    const baseline = await page.evaluate(() => ({
      composer: document.querySelector('.composer-box')!.getBoundingClientRect().bottom,
      panel: document.querySelector('.sidebar')!.getBoundingClientRect().bottom,
    }))
    expect(Math.abs(baseline.composer - baseline.panel)).toBeLessThanOrEqual(1)
    await page.getByRole('button', { name: 'Empty contract session', exact: true }).click()
    await expect(page.locator('.main-scroll .session-history')).toHaveCount(0)
  })
}

// Synthetic management IPC only: never write to the browser host OS key store.
for (const width of [900, 1568]) {
  for (const locale of ['id', 'en'] as const) {
    test(`credential management contract clears secrets and keeps Send disabled in ${locale} at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: width === 900 ? 640 : 890 })
      const remote: string[] = []
      page.on('request', (request) => {
        if (!new URL(request.url()).hostname.match(/^(127\.0\.0\.1|localhost)$/))
          remote.push(request.url())
      })
      await page.addInitScript(
        ({ locale }) => {
          const state = {
            writes: 0,
            deletes: 0,
            fetches: 0,
            modelFail: false,
            modelEmpty: false,
            fail: false,
            preset: '',
            enabled: true,
          }
          Reflect.set(window, 'credentialContractTest', state)
          Reflect.set(window, 'isTauri', true)
          Reflect.set(window, '__TAURI_INTERNALS__', {
            invoke: async (command: string, args: Record<string, unknown> = {}) => {
              switch (command) {
                case 'snapshot':
                  return { locale, projects: [], lastProjectId: null }
                case 'pending_turns':
                  return []
                case 'list_sessions':
                  return []
                case 'provider_status':
                  return {
                    config: { preset: 'open_ai', model: 'synthetic-model' },
                    liveEnabled: false,
                    blocked: false,
                    closed: false,
                    recoveredTurns: 0,
                    pendingTickets: 0,
                  }
                case 'fetch_provider_models':
                  state.fetches++
                  if (state.modelFail)
                    throw { code: 'provider_auth', message: 'RAW_MODEL_ERROR_MUST_NOT_RENDER' }
                  return state.modelEmpty ? [] : ['deepseek-chat', 'deepseek-reasoner']
                case 'credential_policy':
                  return {
                    enabled: state.enabled,
                    maxBytes: 2560,
                    backend: state.enabled ? 'windows_credential_manager' : 'linux_review_required',
                  }
                case 'replace_provider_key':
                  state.writes++
                  state.preset = String(args.preset)
                  // Do not retain even the synthetic key in the test state.
                  if (state.fail)
                    throw { code: 'credential_denied', message: 'RAW_ERROR_MUST_NOT_RENDER' }
                  return
                case 'delete_provider_key':
                  state.deletes++
                  state.preset = String(args.preset)
                  return
                default:
                  throw { code: 'unavailable' }
              }
            },
          })
        },
        { locale },
      )
      await page.goto('/')
      await page.locator('[aria-controls="settings-dialog"]').click()
      await page
        .getByRole('dialog')
        .getByRole('button', { name: 'Provider & Model', exact: true })
        .click()
      const input = page.getByLabel('API Key', { exact: true })
      await expect(input).toBeEnabled()
      await input.fill('synthetic-browser-contract-only')
      await page.keyboard.press('Escape')
      await page.locator('[aria-controls="settings-dialog"]').click()
      await expect(input).toHaveValue('')
      await input.fill('synthetic-provider-switch')
      await page
        .getByRole('combobox', { name: locale === 'id' ? 'Provider' : 'Provider' })
        .selectOption('deep_seek')
      await expect(input).toHaveValue('')
      await input.fill('synthetic-os-write')
      await page
        .getByRole('button', {
          name: locale === 'id' ? 'Simpan API Key' : 'Save API Key',
          exact: true,
        })
        .click()
      await expect(input).toHaveValue('')
      await expect(page.locator('.credential-controls [role="status"]')).toContainText(
        locale === 'id'
          ? 'kirim pesan untuk mencoba provider'
          : 'send a message to try the provider',
      )
      const fetchModels = page.getByRole('button', {
        name: locale === 'id' ? 'Ambil daftar model' : 'Fetch models',
        exact: true,
      })
      expect(await page.evaluate(() => Reflect.get(window, 'credentialContractTest').fetches)).toBe(
        0,
      )
      await fetchModels.click()
      const modelList = page.getByRole('combobox', {
        name: locale === 'id' ? 'Model tersedia' : 'Available models',
      })
      await expect(modelList).toBeEnabled()
      await modelList.selectOption('deepseek-chat')
      await expect(
        page.getByRole('textbox', { name: locale === 'id' ? 'ID model' : 'Model ID' }),
      ).toHaveValue('deepseek-chat')
      await expect(page.locator('body')).not.toContainText('Kredensial OS')
      await expect(page.locator('body')).not.toContainText('OS credentials')
      await page.evaluate(() => {
        Reflect.get(window, 'credentialContractTest').modelFail = true
      })
      await fetchModels.click()
      await expect(page.locator('.model-catalog [role="alert"]')).toBeVisible()
      await expect(modelList).toHaveCount(0)
      await expect(page.locator('body')).not.toContainText('RAW_MODEL_ERROR_MUST_NOT_RENDER')
      await page.evaluate(() => {
        const s = Reflect.get(window, 'credentialContractTest')
        s.modelFail = false
        s.modelEmpty = true
      })
      await fetchModels.click()
      await expect(page.locator('.model-catalog [role="status"]')).toContainText(
        locale === 'id' ? 'tidak mengembalikan' : 'no supported model',
      )
      await input.fill('synthetic-rejected')
      await page.evaluate(() => {
        Reflect.get(window, 'credentialContractTest').fail = true
      })
      await page
        .getByRole('button', {
          name: locale === 'id' ? 'Simpan API Key' : 'Save API Key',
          exact: true,
        })
        .click()
      await expect(page.locator('.credential-controls [role="alert"]')).toBeVisible()
      await expect(input).toHaveValue('')
      await expect(page.locator('body')).not.toContainText('RAW_ERROR_MUST_NOT_RENDER')
      await page
        .getByRole('button', {
          name: locale === 'id' ? 'Hapus API Key' : 'Delete API Key',
          exact: true,
        })
        .click()
      expect(await page.evaluate(() => Reflect.get(window, 'credentialContractTest').deletes)).toBe(
        0,
      )
      await page
        .getByRole('button', {
          name: locale === 'id' ? 'Ya, hapus API Key' : 'Yes, delete API Key',
          exact: true,
        })
        .click()
      await expect(page.locator('.credential-controls [role="status"]')).toContainText(
        locale === 'id' ? 'Penghapusan' : 'deletion',
      )
      expect(
        (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
          .violations,
      ).toEqual([])
      const counts = await page.evaluate(() => Reflect.get(window, 'credentialContractTest'))
      expect(counts).toMatchObject({ writes: 2, deletes: 1, preset: 'deep_seek' })
      await page.evaluate(() => {
        Reflect.get(window, 'credentialContractTest').enabled = false
      })
      await page.keyboard.press('Escape')
      await page.locator('[aria-controls="settings-dialog"]').click()
      await expect(input).toBeDisabled()
      await expect(page.locator('.credential-controls')).toContainText(
        locale === 'id' ? 'API key di Linux' : 'API key storage on Linux',
      )
      await page.keyboard.press('Escape')
      await expect(
        page.getByRole('button', {
          name: locale === 'id' ? 'Kirim pesan' : 'Send message',
          exact: true,
        }),
      ).toBeDisabled()
      expect(remote).toEqual([])
    })
  }
}

for (const width of [900, 1568]) {
  for (const locale of ['id', 'en'] as const) {
    test(`popular and custom provider contract stays gated in ${locale} at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 1100 })
      await page.addInitScript(
        ({ locale }) => {
          let config: unknown = { preset: 'anthropic', model: 'claude-synthetic' }
          const calls: { command: string; args: Record<string, unknown> }[] = []
          Reflect.set(window, 'providerR20Calls', calls)
          Reflect.set(window, 'isTauri', true)
          Reflect.set(window, '__TAURI_INTERNALS__', {
            invoke: async (command: string, args: Record<string, unknown> = {}) => {
              switch (command) {
                case 'snapshot':
                  return { locale, projects: [], lastProjectId: null }
                case 'pending_turns':
                case 'list_sessions':
                  return []
                case 'provider_status':
                  return {
                    config,
                    liveEnabled: false,
                    blocked: false,
                    closed: false,
                    recoveredTurns: 0,
                    pendingTickets: 0,
                  }
                case 'credential_policy':
                  return { enabled: true, maxBytes: 2560, backend: 'windows_credential_manager' }
                case 'fetch_provider_models':
                  calls.push({ command, args })
                  return args.preset === 'anthropic' ? ['claude-synthetic'] : ['gateway-model']
                case 'set_provider_config':
                  calls.push({ command, args })
                  config = args
                  return
                default:
                  throw { code: 'unavailable' }
              }
            },
          })
        },
        { locale },
      )
      await page.goto('/')
      await page.locator('[aria-controls="settings-dialog"]').click()
      const modal = page.getByRole('dialog')
      await modal.getByRole('button', { name: 'Provider & Model', exact: true }).click()
      const provider = modal.getByRole('combobox', { name: 'Provider', exact: true })
      await expect(provider.locator('option')).toHaveCount(9)
      const fetch = modal.getByRole('button', {
        name: locale === 'id' ? 'Ambil daftar model' : 'Fetch models',
        exact: true,
      })
      await fetch.click()
      await expect(
        modal.getByRole('combobox', {
          name: locale === 'id' ? 'Model tersedia' : 'Available models',
        }),
      ).toContainText('claude-synthetic')
      const capture = async (label: string) => {
        if (!process.env.R20_EVIDENCE_DIR || width !== 1568) return
        await mkdir(process.env.R20_EVIDENCE_DIR, { recursive: true })
        await modal.evaluate((el) => {
          let p = el.querySelector('[data-evidence]')
          if (!p) {
            p = document.createElement('div')
            p.setAttribute('data-evidence', '')
            p.textContent = 'IPC SINTETIS · BUKAN NATIVE / LIVE PROVIDER'
            Object.assign((p as HTMLElement).style, {
              position: 'fixed',
              top: '12px',
              left: '50%',
              transform: 'translateX(-50%)',
              zIndex: '99999',
              background: '#26231f',
              color: '#e4b683',
              padding: '9px 16px',
              border: '1px solid #a27e55',
              borderRadius: '8px',
              font: '12px monospace',
              pointerEvents: 'none',
            })
            el.append(p)
          }
        })
        await page.locator('.settings-detail').evaluate((el) => {
          el.scrollTop = 0
        })
        await page.screenshot({
          path: path.join(
            process.env.R20_EVIDENCE_DIR,
            `${new Date().toISOString().slice(0, 10)} — Pengaturan — ${label} — ${locale.toUpperCase()} — IPC Sintetis.png`,
          ),
        })
      }
      await capture('Claude dan Provider Populer')
      await provider.selectOption('custom')
      const name = modal.getByRole('textbox', {
          name: locale === 'id' ? 'Nama provider' : 'Provider name',
        }),
        url = modal.getByRole('textbox', { name: 'Base URL' })
      await name.fill('Gateway Contoh')
      await url.fill('http://127.0.0.1/v1')
      await expect(fetch).toBeDisabled()
      await url.fill('https://api.example.com/v1')
      await fetch.click()
      await modal
        .getByRole('combobox', { name: locale === 'id' ? 'Model tersedia' : 'Available models' })
        .selectOption('gateway-model')
      await capture('Custom Base URL dan API Key')
      await modal
        .getByRole('button', {
          name: locale === 'id' ? 'Simpan konfigurasi' : 'Save configuration',
          exact: true,
        })
        .click()
      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'providerR20Calls')))
        .toEqual([
          { command: 'fetch_provider_models', args: { preset: 'anthropic' } },
          {
            command: 'fetch_provider_models',
            args: {
              preset: 'custom',
              custom: { name: 'Gateway Contoh', baseUrl: 'https://api.example.com/v1' },
            },
          },
          {
            command: 'set_provider_config',
            args: {
              preset: 'custom',
              model: 'gateway-model',
              custom: { name: 'Gateway Contoh', baseUrl: 'https://api.example.com/v1' },
            },
          },
        ])
      const results = await new AxeBuilder({ page }).analyze()
      expect(results.violations).toEqual([])
      await page.keyboard.press('Escape')
      await expect(
        page.getByRole('button', { name: locale === 'id' ? 'Kirim pesan' : 'Send message' }),
      ).toBeDisabled()
    })
  }
}

for (const locale of ['id', 'en'] as const)
  for (const width of [900, 1568]) {
    test(`manual shell defaults stay separate and do not execute at ${width}px in ${locale}`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: 1100 })
      await page.addInitScript(
        ({ locale }) => {
          let preferences: unknown = { terminal: { shell: 'auto' }, agent: { shell: 'auto' } }
          Reflect.set(window, 'shellSaveCalls', [])
          const settings = () => ({
            preferences,
            options: [
              {
                shell: 'pwsh',
                label: 'PowerShell 7',
                path: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe',
              },
              { shell: 'cmd', label: 'CMD', path: 'C:\\Windows\\System32\\cmd.exe' },
              { shell: 'git_bash', label: 'Git Bash', path: null },
            ],
            terminal: { path: 'C:\\Program Files\\PowerShell\\7\\pwsh.exe', dialect: 'powershell' },
            agent: { path: 'C:\\Windows\\System32\\cmd.exe', dialect: 'cmd' },
          })
          Reflect.set(window, 'isTauri', true)
          Reflect.set(window, '__TAURI_INTERNALS__', {
            invoke: async (command: string, args: Record<string, unknown> = {}) => {
              switch (command) {
                case 'snapshot':
                  return { locale, projects: [], lastProjectId: null }
                case 'pending_turns':
                case 'list_sessions':
                  return []
                case 'provider_status':
                  return {
                    config: null,
                    liveEnabled: false,
                    blocked: false,
                    closed: false,
                    recoveredTurns: 0,
                    pendingTickets: 0,
                  }
                case 'shell_settings':
                  return settings()
                case 'pick_shell_executable':
                  return 'C:\\Tools\\bash.exe'
                case 'set_shell_preferences':
                  preferences = args.preferences
                  Reflect.get(window, 'shellSaveCalls').push(preferences)
                  return settings()
                default:
                  throw { code: 'unavailable' }
              }
            },
          })
        },
        { locale },
      )
      await page.goto('/')
      await page.locator('[aria-controls="settings-dialog"]').click()
      const modal = page.getByRole('dialog')
      await modal.getByRole('button', { name: 'Terminal & Shell', exact: true }).click()
      const terminal = modal.getByRole('group', {
        name: locale === 'id' ? 'Terminal pengguna' : 'User terminal',
      })
      await terminal.getByRole('combobox').selectOption('custom')
      await expect(
        modal.getByRole('button', {
          name: locale === 'id' ? 'Simpan pengaturan shell' : 'Save shell settings',
        }),
      ).toBeDisabled()
      await terminal
        .getByRole('button', { name: locale === 'id' ? 'Pilih executable…' : 'Choose executable…' })
        .click()
      await terminal
        .getByRole('combobox', {
          name: locale === 'id' ? 'Sintaks shell custom' : 'Custom shell syntax',
        })
        .selectOption('posix')
      const agent = modal.getByRole('group', {
        name: locale === 'id' ? 'Eksekusi perintah AI' : 'AI command execution',
      })
      await agent.getByRole('combobox').selectOption('cmd')
      if (process.env.R21_EVIDENCE_DIR && width === 1568) {
        await mkdir(process.env.R21_EVIDENCE_DIR, { recursive: true })
        await modal.evaluate((el) => {
          const p = document.createElement('div')
          p.textContent = 'IPC SINTETIS · PENGATURAN SAJA · BUKAN EKSEKUSI SHELL'
          Object.assign(p.style, {
            position: 'fixed',
            top: '12px',
            left: '50%',
            transform: 'translateX(-50%)',
            zIndex: '99999',
            background: '#26231f',
            color: '#e4b683',
            padding: '9px 16px',
            borderRadius: '8px',
            font: '12px monospace',
          })
          el.append(p)
        })
        await page.locator('.settings-detail').evaluate((el) => {
          el.scrollTop = 0
        })
        await page.screenshot({
          path: path.join(
            process.env.R21_EVIDENCE_DIR,
            `${new Date().toISOString().slice(0, 10)} — Pengaturan — Shell Manual — ${locale.toUpperCase()} — IPC Sintetis.png`,
          ),
        })
      }
      await modal
        .getByRole('button', {
          name: locale === 'id' ? 'Simpan pengaturan shell' : 'Save shell settings',
        })
        .click()
      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'shellSaveCalls')))
        .toEqual([
          {
            terminal: { shell: 'custom', path: 'C:\\Tools\\bash.exe', dialect: 'posix' },
            agent: { shell: 'cmd' },
          },
        ])
      await expect(modal.getByRole('status')).toContainText(
        locale === 'id' ? 'Tidak ada proses' : 'No process',
      )
      expect((await new AxeBuilder({ page }).analyze()).violations).toEqual([])
    })
  }

// Renderer integration only: these fixtures NEVER create an OS terminal or provider request.
for (const width of [900, 1568]) {
  for (const locale of ['id', 'en'] as const) {
    test(`combined homepage tools use explicit bounded IPC and isolated static preview in ${locale} at ${width}px`, async ({
      page,
    }) => {
      await page.setViewportSize({ width, height: width === 900 ? 640 : 940 })
      await page.addInitScript(
        ({ locale }) => {
          const project = {
            id: 'homepage-project',
            name: 'Loka Site',
            path: '/synthetic/homepage-fixture',
          }
          const session = {
            id: 'homepage-session',
            title: 'Homepage session',
            projectId: project.id,
            locale,
            backend: 'text',
            accessMode: 'read_only',
          }
          const state = {
            starts: [] as unknown[],
            inputs: [] as string[],
            resizes: [] as unknown[],
            closes: 0,
            previews: [] as unknown[],
            activity: [] as { id: string; timeMs: number; operation: string; ok: boolean }[],
            turns: [] as string[],
            terminals: [] as unknown[],
            acked: false,
          }
          Reflect.set(window, 'homepageContract', state)
          Reflect.set(window, 'isTauri', true)
          Reflect.set(window, '__TAURI_INTERNALS__', {
            invoke: async (command: string, args: Record<string, unknown> = {}) => {
              switch (command) {
                case 'snapshot':
                  return { locale, projects: [project], lastProjectId: project.id }
                case 'activate_recent':
                  return project
                case 'list_directory':
                  return {
                    entries: [{ name: 'index.html', path: 'index.html', kind: 'file' }],
                    truncated: false,
                    skippedEntries: 0,
                  }
                case 'read_text':
                  return {
                    path: 'index.html',
                    bytes: 100,
                    content:
                      '<h1>Static fixture</h1><script>parent.STATIC_ESCAPE=true</script><form action="https://example.invalid"><button>blocked submit</button></form>',
                  }
                case 'list_sessions':
                  return args.projectId === project.id ? [session] : []
                case 'list_turns':
                  return []
                case 'pending_turns':
                  return []
                case 'provider_status':
                  return {
                    config: { preset: 'open_ai', model: 'synthetic-text-only' },
                    liveEnabled: true,
                    blocked: false,
                    closed: false,
                    pendingTickets: 0,
                    recoveredTurns: 0,
                  }
                case 'start_turn':
                  if (args.projectFile) {
                    Reflect.set(window, 'reviewedProjectFile', args.projectFile)
                    Reflect.set(
                      window,
                      'reviewedStarts',
                      (Number(Reflect.get(window, 'reviewedStarts')) || 0) + 1,
                    )
                    throw { code: 'file_changed' }
                  }
                  state.turns.push(String(args.text))
                  return { sessionId: session.id, turnId: 'homepage-turn' }
                case 'poll_turn':
                  return {
                    events: [],
                    outcome: {
                      status: 'finished',
                      turn: {
                        id: 'homepage-turn',
                        sessionId: session.id,
                        ordinal: 1,
                        state: 'completed',
                        userText: state.turns[0],
                        assistantText: 'Synthetic text response — no real provider',
                        errorCode: null,
                      },
                    },
                  }
                case 'acknowledge_turn':
                  state.acked = true
                  return
                case 'shell_settings':
                  return {
                    platform: 'linux',
                    preferences: { terminal: { shell: 'auto' }, agent: { shell: 'auto' } },
                    detectedTerminal: '/bin/sh',
                    detectedAgent: '/bin/sh',
                    options: [{ shell: 'sh', label: 'sh', path: '/bin/sh', dialect: 'posix' }],
                  }
                case 'terminal_list':
                  return state.terminals
                case 'terminal_start': {
                  state.starts.push(args)
                  const terminal = {
                    id: 'terminal-fixture',
                    projectId: project.id,
                    cwd: project.path,
                    shell: 'sh',
                    exitCode: null,
                  }
                  state.terminals = [terminal]
                  return terminal
                }
                case 'terminal_poll': {
                  const bytes = Array.from(
                    new TextEncoder().encode(
                      'Synthetic PTY output (IPC fixture, not native execution)\r\n$ ',
                    ),
                  )
                  return {
                    bytes: args.cursor ? [] : bytes,
                    cursor: bytes.length,
                    truncated: false,
                    exitCode: null,
                    done: false,
                  }
                }
                case 'terminal_input':
                  state.inputs.push(String(args.data))
                  return
                case 'terminal_resize':
                  state.resizes.push(args)
                  return
                case 'terminal_close':
                  state.closes++
                  state.terminals = []
                  return
                case 'project_changes':
                  return {
                    status: ' M index.html\n?? notes.txt',
                    diff: 'diff --git a/index.html b/index.html\n-previous\n+homepage fixture',
                    diffUnavailable: false,
                  }
                case 'get_activity':
                  return [...state.activity]
                case 'clear_activity':
                  state.activity = []
                  return
                case 'open_project_preview':
                  state.previews.push(args)
                  state.activity.unshift({
                    id: 'synthetic-activity',
                    timeMs: Date.now(),
                    operation: 'openProjectPreview',
                    ok: true,
                  })
                  return
                default:
                  throw { code: 'unavailable', message: 'RAW_FIXTURE_ERROR_MUST_NOT_RENDER' }
              }
            },
          })
        },
        { locale },
      )
      const en = locale === 'en'
      await page.goto('/')
      await page.locator('.left-toggle').click()
      await page.getByRole('button', { name: 'Homepage session', exact: true }).click()
      const draft = page.getByRole('textbox', { name: en ? 'Message draft' : 'Draf pesan' })
      await draft.fill('Review this attachment')
      await page.locator('input[type="file"]').setInputFiles({
        name: 'notes.md',
        mimeType: 'text/markdown',
        buffer: Buffer.from('Synthetic text attachment\nNo secrets.'),
      })
      const composer = page.locator('.composer-input-surface')
      await expect(composer.locator('.attachment-list li')).toHaveText('notes.md')
      expect(
        await composer.evaluate((el) => {
          const draft = el.querySelector('textarea')!.getBoundingClientRect()
          const files = el.querySelector('.attachment-list')!.getBoundingClientRect()
          const controls = el.querySelector('.composer-controls')!.getBoundingClientRect()
          return draft.bottom <= files.top && files.bottom <= controls.top
        }),
      ).toBe(true)
      await expect(page.locator('.composer-privacy')).toHaveCount(0)
      if (width === 1568 && !en) await evidence(page, 'attachment_composer_id')
      if (process.env.COMPOSER_EVIDENCE && width === 1568 && !en) {
        await page.screenshot({ path: process.env.COMPOSER_EVIDENCE })
      }
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').turns)).toEqual([])
      await page.locator('.right-toggle').click()
      await page.getByRole('tab', { name: en ? 'Changes' : 'Perubahan', exact: true }).click()
      await expect(page.locator('.project-diff')).toContainText('+homepage fixture')
      if (process.env.R22_EVIDENCE_DIR && width === 1568) {
        await mkdir(process.env.R22_EVIDENCE_DIR, { recursive: true })
        await page.evaluate(() => {
          const p = document.createElement('div')
          p.id = 'r22-watermark'
          p.textContent = 'R22 · IPC SINTETIS · BUKAN NATIVE / PROVIDER SMOKE'
          Object.assign(p.style, {
            position: 'fixed',
            top: '12px',
            right: '18px',
            zIndex: '99999',
            background: '#26231f',
            color: '#e4b683',
            padding: '9px 14px',
            borderRadius: '8px',
            font: '11px monospace',
          })
          document.body.append(p)
        })
        await page.screenshot({
          path: path.join(
            process.env.R22_EVIDENCE_DIR,
            `${new Date().toISOString().slice(0, 10)} — Chat — Lampiran dan Perubahan — ${locale.toUpperCase()} — IPC Sintetis.png`,
          ),
        })
      }
      await page
        .getByRole('button', { name: en ? 'Send message' : 'Kirim pesan', exact: true })
        .click()
      await expect(
        page.getByText('Synthetic text response — no real provider', { exact: true }),
      ).toBeVisible()
      const turns = await page.evaluate(() => Reflect.get(window, 'homepageContract').turns)
      expect(turns).toHaveLength(1)
      expect(turns[0]).toContain('Synthetic text attachment')
      expect(turns[0]).toContain('untrusted user data')
      await expect(page.locator('.attachment-list')).toHaveCount(0)
      await page.getByRole('tab', { name: en ? 'Files' : 'Berkas', exact: true }).click()
      await page.getByRole('button', { name: 'index.html', exact: true }).click()
      await page.getByRole('tab', { name: 'Preview', exact: true }).click()
      const iframe = page.locator('.static-project-preview')
      await expect(iframe).toHaveAttribute('sandbox', '')
      await expect(
        page
          .frameLocator('.static-project-preview')
          .getByRole('heading', { name: 'Static fixture' }),
      ).toBeVisible()
      expect(await page.evaluate(() => Reflect.get(window, 'STATIC_ESCAPE'))).toBeUndefined()
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').previews)).toEqual(
        [],
      )
      await page
        .getByRole('button', { name: en ? 'Open app preview' : 'Buka preview aplikasi' })
        .click()
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').previews)).toEqual([
        { projectId: 'homepage-project', port: 5173 },
      ])
      await page.getByRole('tab', { name: en ? 'Activity' : 'Aktivitas', exact: true }).click()
      await expect(page.locator('.activity-list')).toContainText('openProjectPreview')
      await expect(page.locator('.activity-list')).not.toContainText('Synthetic text attachment')
      await page
        .getByRole('button', { name: en ? 'Clear activity' : 'Bersihkan aktivitas' })
        .click()
      await expect(page.locator('.activity-list li')).toHaveCount(0)
      await page.getByRole('button', { name: 'Terminal', exact: true }).click()
      await expect(page.locator('.workspace-header .context-eyebrow')).toHaveCount(0)
      const start = page.getByRole('button', {
        name: en ? 'New terminal' : 'Terminal baru',
        exact: true,
      })
      page.once('dialog', (dialog) => dialog.dismiss())
      await start.click()
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').starts)).toEqual([])
      page.once('dialog', (dialog) => dialog.accept())
      await start.click()
      await expect(page.locator('.xterm')).toBeVisible()
      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'homepageContract').resizes.length))
        .toBeGreaterThan(0)
      await page.locator('.xterm-helper-textarea').fill('')
      await page.locator('.xterm-helper-textarea').pressSequentially('echo fixture')
      await expect
        .poll(() => page.evaluate(() => Reflect.get(window, 'homepageContract').inputs.join('')))
        .toContain('echo fixture')
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').starts)).toEqual([
        { projectId: 'homepage-project', selection: null, cols: 80, rows: 24, confirmed: true },
      ])
      if (process.env.R22_EVIDENCE_DIR && width === 1568)
        await page.screenshot({
          path: path.join(
            process.env.R22_EVIDENCE_DIR,
            `${new Date().toISOString().slice(0, 10)} — Terminal — Sesi Aktif — ${locale.toUpperCase()} — IPC Sintetis.png`,
          ),
        })
      page.once('dialog', (dialog) => dialog.accept())
      await page
        .getByRole('button', {
          name: new RegExp(en ? 'Close terminal and stop' : 'Tutup terminal dan hentikan'),
        })
        .click()
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').closes)).toBe(1)
      await page
        .locator('.main-navigation')
        .getByRole('button', { name: 'Chat', exact: true })
        .click()
      await page.getByRole('tab', { name: en ? 'Files' : 'Berkas', exact: true }).click()
      await page.getByRole('button', { name: 'index.html', exact: true }).click()
      await page
        .getByRole('button', { name: en ? 'Ask about this file' : 'Tanya tentang file ini' })
        .click()
      await page
        .getByRole('button', { name: en ? 'Send message' : 'Kirim pesan', exact: true })
        .click()
      // The stale-file verdict never nags: one silent refresh retry happens behind
      // the scenes (still rejected by this contract stub) and no warning renders.
      await page.waitForFunction(() => Number(Reflect.get(window, 'reviewedStarts') ?? 0) >= 2)
      await expect(page.getByRole('alert')).toHaveCount(0)
      expect(await page.evaluate(() => Reflect.get(window, 'reviewedProjectFile'))).toMatchObject({
        projectId: 'homepage-project',
        path: 'index.html',
        content: expect.stringContaining('Static fixture'),
      })
      expect(await page.evaluate(() => Reflect.get(window, 'homepageContract').turns)).toHaveLength(
        1,
      )
      await expect(page.locator('.attachment-list')).toContainText('index.html')
      if (!en && width === 1568 && process.env.DEMO_EVIDENCE_DIR) {
        await mkdir(process.env.DEMO_EVIDENCE_DIR, { recursive: true })
        await page.screenshot({
          path: path.join(
            process.env.DEMO_EVIDENCE_DIR,
            `${new Date().toISOString().slice(0, 10)} — Demo — File Berubah — ID — Simulasi.png`,
          ),
        })
      }
      expect(
        (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
          .violations,
      ).toEqual([])
      await expect(page.locator('body')).not.toContainText('RAW_FIXTURE_ERROR_MUST_NOT_RENDER')
    })
  }
}

test('opt-in file-chat mock streams, stops, and keeps partial output in session history', async ({
  page,
}) => {
  await page.goto('/?demo=file-chat')
  await openSample(page)
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await page.getByRole('button', { name: 'Tanya tentang file ini' }).click()
  await page.getByRole('button', { name: 'Buka navigasi' }).click()
  await page.getByRole('button', { name: 'Demo README' }).click()
  await page.getByRole('button', { name: 'Kirim pesan' }).click()
  const response = page.locator('.live-turn pre').last()
  await expect(response).toContainText('Simulasi (bukan')
  await expect(page.locator('.live-turn .chat-message-assistant')).toHaveAttribute(
    'data-streaming',
    'true',
  )
  await evidence(page, 'demo_streaming_id')
  const sides = await page.locator('.live-turn .history-turn').evaluate((turn) => {
    const bounds = turn.getBoundingClientRect()
    const user = turn.querySelector('.chat-message-user')!.getBoundingClientRect()
    const assistant = turn.querySelector('.chat-message-assistant')!.getBoundingClientRect()
    return {
      userRight: Math.abs(bounds.right - user.right),
      assistantLeft: Math.abs(bounds.left - assistant.left),
    }
  })
  await expect(page.locator('.live-turn .chat-message-user h2')).toHaveCount(0)
  await expect(page.locator('.workspace-header')).not.toContainText('Hanya baca')
  expect(sides.userRight).toBeLessThanOrEqual(1)
  expect(sides.assistantLeft).toBeLessThanOrEqual(1)
  await page.getByRole('button', { name: 'Hentikan respons' }).click()
  await expect(page.locator('.live-turn').getByRole('status')).toHaveText('Dibatalkan')
  await expect(page.locator('.live-turn .chat-message-assistant')).toHaveAttribute(
    'data-streaming',
    'false',
  )
  const partial = await response.innerText()
  expect(partial).not.toContain('aset statis.')
  await page.getByRole('button', { name: 'Sesi baru', exact: true }).click()
  await page.getByRole('textbox', { name: 'Judul sesi' }).fill('Sesi terpisah')
  await page.getByRole('button', { name: 'Buat sesi', exact: true }).click()
  await expect(page.locator('.history-turn')).toHaveCount(0)
  await page.getByRole('button', { name: 'Demo README' }).click()
  await expect(page.locator('.history-turn pre').last()).toHaveText(partial)
})

test('demo reviews a diff, applies only after explicit approval, and checks the sample file', async ({
  page,
}) => {
  await page.goto('/?demo=file-chat')
  await openSample(page)
  await page.getByRole('button', { name: 'Buka navigasi' }).click()
  await page.getByRole('button', { name: 'Demo README' }).click()
  const draft = page.getByRole('textbox', { name: 'Draf pesan' })
  const send = page.getByRole('button', { name: 'Kirim pesan' })
  const card = page.getByRole('group', { name: 'Simulasi · Permintaan baca file' })
  await draft.fill('/diff Ubah judul README.md')
  await send.click()
  await expect(card).toContainText('README.md')
  await expect(page.locator('.demo-tool-card pre')).toHaveCount(0)
  await evidence(page, 'demo_read_approval_id')
  await card.getByRole('button', { name: 'Tolak' }).click()
  await expect(page.locator('.live-turn pre').last()).toContainText('README.md tidak dibaca.')
  await expect(page.locator('.demo-tool-card pre')).toHaveCount(0)
  await draft.fill('/diff Ubah judul README.md')
  await expect(send).toBeEnabled()
  await send.click()
  await card.getByRole('button', { name: 'Izinkan baca' }).click()
  const diff = page.getByRole('region', { name: 'Usulan diff · Simulasi' })
  const turn = page.locator('.live-turn')
  await expect(turn.locator('.turn-activity [role="status"]')).toHaveText('Selesai')
  await expect(turn.locator('.chat-message-assistant h2')).toHaveCount(0)
  await expect(diff).toContainText('+# Loka Studio')
  await expect(page.locator('.live-turn')).toContainText('Tidak ada file yang diubah.')
  if (process.env.DEMO_EVIDENCE_DIR) {
    await mkdir(process.env.DEMO_EVIDENCE_DIR, { recursive: true })
    await page.screenshot({
      path: path.join(
        process.env.DEMO_EVIDENCE_DIR,
        `${new Date().toISOString().slice(0, 10)} — Demo — Usulan Diff — ID — Simulasi.png`,
      ),
    })
  }
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await expect(page.locator('.code-content')).toContainText('# Loka\n')
  await expect(page.locator('.code-content')).not.toContainText('# Loka Studio')
  await page.locator('.main-navigation').getByRole('button', { name: 'Chat', exact: true }).click()
  await expect(diff.getByRole('button', { name: 'Cek file contoh' })).toHaveCount(0)
  await diff.getByRole('button', { name: 'Terapkan di simulasi' }).click()
  await expect(diff).toContainText('Perubahan diterapkan ke file contoh.')
  await diff.getByRole('button', { name: 'Cek file contoh' }).click()
  await expect(diff).toContainText('Pemeriksaan contoh lulus')
  if (process.env.DEMO_EVIDENCE_DIR) {
    await page.screenshot({
      path: path.join(
        process.env.DEMO_EVIDENCE_DIR,
        `${new Date().toISOString().slice(0, 10)} — Demo — Terapkan dan Cek — ID — Simulasi.png`,
      ),
    })
  }
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await expect(page.locator('.code-content')).toContainText('# Loka Studio\n')
  await page.reload()
  await openSample(page)
  await page.getByRole('button', { name: 'README.md', exact: true }).click()
  await expect(page.locator('.code-content')).toContainText('# Loka\n')
})

// Real renderer/native adapter, synthetic IPC only: NOT a provider or OS read.
for (const [approve, review] of [
  [true, false],
  [false, false],
  [true, true],
]) {
  test(`production read consent stays opt-in and ticket-bound (approve=${approve}, review=${review})`, async ({
    page,
  }) => {
    await page.addInitScript(() => {
      const project = { id: 'read-project', name: 'Read project', path: '/synthetic/read-project' }
      const ticket = { sessionId: 'read-session', turnId: 'read-turn' }
      const state = {
        started: false,
        active: false,
        acknowledged: false,
        decision: null as boolean | null,
        starts: [] as Record<string, unknown>[],
        decisions: [] as Record<string, unknown>[],
        reads: 0,
      }
      Reflect.set(window, 'readConsentContract', state)
      Reflect.set(window, 'isTauri', true)
      Reflect.set(window, '__TAURI_INTERNALS__', {
        invoke: async (command: string, args: Record<string, unknown> = {}) => {
          switch (command) {
            case 'snapshot':
              return { locale: 'en', projects: [project], lastProjectId: project.id }
            case 'activate_recent':
              return project
            case 'list_directory':
              return { entries: [], truncated: false, skippedEntries: 0 }
            case 'read_text':
              state.reads++
              throw { code: 'permission_denied' }
            case 'provider_status':
              return {
                config: { preset: 'open_ai', model: 'synthetic' },
                liveEnabled: true,
                blocked: false,
                closed: false,
                recoveredTurns: 0,
                pendingTickets: state.active ? 1 : 0,
              }
            case 'pending_turns':
              return state.active ? [ticket] : []
            case 'list_sessions':
              return args.projectId === project.id
                ? [
                    {
                      id: ticket.sessionId,
                      projectId: project.id,
                      title: 'Read consent session',
                      locale: 'en',
                      backend: 'text',
                      accessMode: 'read_only',
                    },
                  ]
                : []
            case 'list_turns':
              return []
            case 'start_turn':
              state.started = true
              state.active = true
              state.starts.push(args)
              return ticket
            case 'poll_turn':
              return state.decision === null
                ? {
                    events: [],
                    outcome: null,
                    readApproval: {
                      requestId: 'read-request',
                      projectId: project.id,
                      paths: ['README.md'],
                      reviewOnly: state.starts[0]?.requestChangeReview === true,
                    },
                  }
                : {
                    events: [],
                    outcome: {
                      status: 'finished',
                      turn: {
                        id: ticket.turnId,
                        sessionId: ticket.sessionId,
                        ordinal: 1,
                        userText: 'Explain README.md',
                        assistantText: state.decision ? 'Synthetic answer after consent' : '',
                        state: state.decision ? 'completed' : 'cancelled',
                        errorCode: state.decision ? null : 'cancelled',
                      },
                    },
                  }
            case 'decide_project_read':
              state.decisions.push(args)
              state.decision = args.approve === true
              return
            case 'acknowledge_turn':
              state.acknowledged = true
              state.active = false
              return
            case 'stop_turn':
              state.decision = false
              return true
            default:
              throw { code: 'unavailable' }
          }
        },
      })
    })
    await page.goto('/')
    await page.getByRole('button', { name: 'Open navigation' }).click()
    await page.getByRole('button', { name: 'Read consent session', exact: true }).click()
    const optIn = page.getByRole('checkbox', {
      name: 'Allow AI to request up to four project files for this task',
    })
    await expect(optIn).not.toBeChecked()
    await optIn.check()
    const reviewOption = page.getByRole('checkbox', {
      name: 'Request a change proposal for review only — no file writes',
    })
    await expect(reviewOption).not.toBeChecked()
    if (review) await reviewOption.check()
    await page.getByRole('textbox', { name: 'Message draft' }).fill('Explain README.md')
    await page.getByRole('button', { name: 'Send message' }).click()
    const approval = page.getByRole('group', { name: 'Project file read approval' })
    await expect(approval).toContainText('README.md')
    await expect(approval).toContainText('Not read yet')
    await expect(approval).toContainText('sent to the provider')
    if (review) await expect(approval).toContainText('stored as text in local chat history')
    expect(await page.evaluate(() => Reflect.get(window, 'readConsentContract').decisions)).toEqual(
      [],
    )
    await approval
      .getByRole('button', {
        name: approve ? 'Read listed files and send to provider' : 'Deny read',
      })
      .click()
    await expect(approval).toHaveCount(0)
    await expect
      .poll(() => page.evaluate(() => Reflect.get(window, 'readConsentContract').acknowledged))
      .toBe(true)
    await expect(optIn).not.toBeChecked()
    const state = await page.evaluate(() => Reflect.get(window, 'readConsentContract'))
    expect(state.reads).toBe(0)
    expect(state.starts).toEqual([
      {
        sessionId: 'read-session',
        text: 'Explain README.md',
        requestProjectRead: true,
        ...(review ? { requestChangeReview: true } : {}),
      },
    ])
    expect(state.decisions).toEqual([
      { sessionId: 'read-session', turnId: 'read-turn', requestId: 'read-request', approve },
    ])
  })
}

// --- E1e: command gate + audit log, mock-native contract (doc §3 #1 and #4) ---
type GateRule = { id: string; action: 'command' | 'write'; pattern: string; decision: string }
type GateAuditRow = {
  seq: number
  timeMs: number
  actor: string
  action: string
  target: string
  decision: string
  ruleId: string | null
  ok: boolean
}
// The injected bridge mirrors the Rust command gate contract: clean lines
// resolve against merged global-then-project rules (project wins the last
// match), risky lines ask and hold the Enter, denied lines never execute, and
// every decision is recorded in order. Assertions read the mock state so "not
// executed" is proven, not just the absence of a dialog.
function gateScenario() {
  return () => {
    const project = { id: 'gate-project', name: 'Gate Project', path: '/synthetic/gate-fixture' }
    const session = {
      id: 'gate-session',
      title: 'Gate session',
      projectId: project.id,
      locale: 'id',
      backend: 'text',
      accessMode: 'read_only',
    }
    const review = {
      proposalId: 'gate-proposal',
      sessionId: session.id,
      turnId: 'gate-turn',
      projectId: project.id,
      path: 'notes.txt',
      before: 'old notes\n',
      after: 'new notes\n',
      status: 'pending',
    }
    const state = {
      line: '',
      held: '',
      pending: [] as { id: string; terminalId: string; command: string; ruleId: string | null }[],
      executed: [] as string[],
      denied: [] as string[],
      audit: [] as GateAuditRow[],
      seq: 0,
      next: 0,
      rules: { global: [] as GateRule[], project: [] as GateRule[] },
      exportLines: [] as string[],
      applied: [] as string[],
      review,
    }
    Reflect.set(window, 'gateContract', state)
    const pushAudit = (
      actor: string,
      action: string,
      target: string,
      decision: string,
      ruleId: string | null,
    ) => {
      state.audit.push({
        seq: ++state.seq,
        timeMs: Date.now(),
        actor,
        action,
        target,
        decision,
        ruleId,
        ok: true,
      })
    }
    const normalize = (text: string) => text.toLowerCase().trim().split(/\s+/).join(' ')
    const glob = (pattern: string, text: string) => {
      const p = normalize(pattern)
      const t = normalize(text)
      if (!p.includes('*')) return p === t
      const pieces = p.split('*')
      return (
        t.startsWith(pieces[0]) &&
        t.endsWith(pieces[pieces.length - 1]) &&
        pieces[0].length + pieces[pieces.length - 1].length <= t.length
      )
    }
    const risk = (line: string) => {
      const lower = normalize(line)
      if (/(^| )(rm|rmdir|del|erase|rd|shred|unlink)( |$)/.test(lower)) return 'delete'
      if (/^git (push|merge)( |$)/.test(lower)) return 'git_publish'
      if (/^(npm|pnpm|yarn|pip|pip3|cargo|go) (install|i|add)( |$)/.test(lower)) return 'install'
      return null
    }
    const resolveLine = (line: string) => {
      const merged = [...state.rules.global, ...state.rules.project]
      let winner: GateRule | null = null
      for (const rule of merged) {
        if (rule.action === 'command' && glob(rule.pattern, line)) winner = rule
      }
      if (winner) return { decision: winner.decision, ruleId: winner.id }
      return risk(line) ? { decision: 'ask', ruleId: null } : { decision: 'allow', ruleId: null }
    }
    const feed = (terminalId: string, data: string) => {
      if (state.pending.length) {
        state.held += data
        return
      }
      state.line += data
      let index = state.line.indexOf('\r')
      while (index >= 0) {
        const line = state.line.slice(0, index)
        state.line = state.line.slice(index + 1)
        index = state.line.indexOf('\r')
        if (!line.trim()) continue
        const verdict = resolveLine(line)
        if (verdict.decision === 'allow') {
          state.executed.push(line)
          pushAudit('user', 'command', line, 'allow', verdict.ruleId)
        } else if (verdict.decision === 'deny') {
          state.denied.push(line)
          pushAudit('user', 'command', line, 'deny', verdict.ruleId)
        } else {
          pushAudit('user', 'command', line, 'ask', verdict.ruleId)
          state.pending.push({
            id: `cmd-${++state.next}`,
            terminalId,
            command: line,
            ruleId: verdict.ruleId,
          })
        }
      }
    }
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [project], lastProjectId: project.id }
          case 'activate_recent':
            return project
          case 'list_sessions':
            return [session]
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'create_session':
            return session
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-text-only' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'shell_settings':
            return {
              platform: 'linux',
              preferences: { terminal: { shell: 'auto' }, agent: { shell: 'auto' } },
              detectedTerminal: '/bin/sh',
              detectedAgent: '/bin/sh',
              options: [{ shell: 'sh', label: 'sh', path: '/bin/sh', dialect: 'posix' }],
            }
          case 'terminal_list':
            return [
              {
                id: 'gate-terminal',
                projectId: project.id,
                cwd: project.path,
                shell: 'sh',
                exitCode: null,
              },
            ]
          case 'terminal_start':
            return {
              id: 'gate-terminal',
              projectId: project.id,
              cwd: project.path,
              shell: 'sh',
              exitCode: null,
            }
          case 'terminal_poll': {
            const bytes = Array.from(new TextEncoder().encode('$ '))
            return {
              bytes: args.cursor ? [] : bytes,
              cursor: bytes.length,
              truncated: false,
              exitCode: null,
              done: false,
            }
          }
          case 'terminal_input':
            feed('gate-terminal', String(args.data))
            return
          case 'command_pending':
            return [...state.pending]
          case 'command_decide': {
            const id = String(args.requestId)
            const entry = state.pending.find((item) => item.id === id)
            state.pending = state.pending.filter((item) => item.id !== id)
            if (!entry) throw { code: 'not_found' }
            const approve = args.approve === true
            if (approve) state.executed.push(entry.command)
            else state.denied.push(entry.command)
            pushAudit('user', 'approval', entry.command, approve ? 'allow' : 'deny', entry.ruleId)
            const replay = state.held
            state.held = ''
            if (replay) feed('gate-terminal', replay)
            return
          }
          case 'command_rules':
            return { rules: args.scope ? [...state.rules.project] : [...state.rules.global] }
          case 'save_command_rules': {
            const rules = (args.rules as { rules: GateRule[] }).rules
            if (args.scope) state.rules.project = rules
            else state.rules.global = rules
            return
          }
          case 'audit_entries':
            return [...state.audit]
              .sort((a, b) => b.seq - a.seq)
              .slice(0, Number(args.limit ?? 200))
          case 'export_audit_log': {
            state.exportLines = [...state.audit]
              .sort((a, b) => a.seq - b.seq)
              .map((row) => JSON.stringify(row))
            return '/synthetic/trulek-audit.jsonl'
          }
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'start_turn':
            return { sessionId: session.id, turnId: 'gate-turn' }
          case 'poll_turn':
            return {
              events: [],
              outcome: {
                status: 'finished',
                turn: {
                  id: 'gate-turn',
                  sessionId: session.id,
                  ordinal: 1,
                  state: 'completed',
                  userText: 'Perbaiki notes',
                  assistantText: 'Synthetic text response — no real provider',
                  errorCode: null,
                },
              },
              changeReview: { ...state.review },
            }
          case 'acknowledge_turn':
            return
          case 'decide_project_read':
            return
          case 'decide_change_review':
            state.review = {
              ...state.review,
              status: args.accept === true ? 'accepted' : 'rejected',
            }
            return { ...state.review }
          case 'preflight_change_review':
            return {
              proposalId: state.review.proposalId,
              sessionId: session.id,
              turnId: 'gate-turn',
              projectId: project.id,
              path: state.review.path,
              currentBytes: 10,
              proposedBytes: 10,
            }
          case 'request_change_apply':
            return {
              requestId: 'gate-apply',
              proposalId: state.review.proposalId,
              sessionId: session.id,
              turnId: 'gate-turn',
              projectId: project.id,
              path: state.review.path,
            }
          case 'decide_change_apply': {
            const request = args.request as { path: string }
            const approve = args.approve === true
            const merged = [...state.rules.global, ...state.rules.project]
            let winner: GateRule | null = null
            for (const rule of merged) {
              if (rule.action === 'write' && glob(rule.pattern, request.path)) winner = rule
            }
            if (approve && winner?.decision === 'deny') {
              pushAudit('agent', 'write', request.path, 'deny', winner.id)
              throw { code: 'permission_denied' }
            }
            if (!approve) {
              pushAudit('user', 'approval', request.path, 'deny', winner?.id ?? null)
              return { ...request, requestId: 'gate-apply', applied: false }
            }
            state.applied.push(request.path)
            pushAudit('agent', 'write', request.path, 'allow', winner?.id ?? null)
            return { ...request, requestId: 'gate-apply', applied: true }
          }
          default:
            throw { code: 'unavailable', message: 'RAW_FIXTURE_ERROR_MUST_NOT_RENDER' }
        }
      },
    })
  }
}

async function gateState(page: Page) {
  return page.evaluate(() => {
    const state = Reflect.get(window, 'gateContract') as {
      executed: string[]
      denied: string[]
      applied: string[]
      exportLines: string[]
      audit: GateAuditRow[]
    }
    return {
      executed: state.executed,
      denied: state.denied,
      applied: state.applied,
      exportLines: state.exportLines,
      audit: state.audit.map((row) => `${row.action}:${row.target}:${row.decision}`),
    }
  })
}

test.describe('command gate and audit log (mock-native, not native execution)', () => {
  test('ordinary commands run automatically; risky commands hold at the dialog; deny never runs; project rules decide without dialogs; the export log keeps order', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(gateScenario())
    await page.goto('/')
    await page.getByRole('button', { name: 'Terminal', exact: true }).click()
    await page.locator('.terminal-session-title').click()
    const screen = page.locator('.terminal-workspace .xterm')
    await expect(screen).toBeVisible()
    const dialog = page.getByRole('dialog', { name: 'Persetujuan perintah' })

    // Ordinary commands run automatically with no dialog (doc §3 #1).
    await screen.click()
    await page.keyboard.type('npm test')
    await page.keyboard.press('Enter')
    await expect.poll(async () => (await gateState(page)).executed).toContain('npm test')
    await expect(dialog).toHaveCount(0)

    // A risky delete holds the Enter at the dialog; Tolak never executes it.
    await page.keyboard.type('rm -rf build')
    await page.keyboard.press('Enter')
    await expect(dialog).toBeVisible()
    await expect(dialog).toContainText('rm -rf build')
    await evidence(page, 'e1_command_approval_id')
    await dialog.getByRole('button', { name: 'Tolak', exact: true }).click()
    await expect(dialog).toHaveCount(0)
    let state = await gateState(page)
    expect(state.denied).toContain('rm -rf build')
    expect(state.executed).not.toContain('rm -rf build')

    // git push (publish risk) asks; Izinkan with "Ingat" remembers an allow rule.
    await screen.click()
    await page.keyboard.type('git push origin main')
    await page.keyboard.press('Enter')
    await expect(dialog).toBeVisible()
    await dialog.getByRole('checkbox', { name: 'Ingat untuk proyek ini' }).check()
    await dialog.getByRole('button', { name: 'Izinkan', exact: true }).click()
    await expect(dialog).toHaveCount(0)
    await expect
      .poll(async () => (await gateState(page)).executed)
      .toContain('git push origin main')

    // The remembered command now resolves automatically without a dialog.
    await screen.click()
    await page.keyboard.type('git push origin main')
    await page.keyboard.press('Enter')
    await expect
      .poll(
        async () =>
          (await gateState(page)).executed.filter((line) => line === 'git push origin main').length,
      )
      .toBe(2)
    await expect(dialog).toHaveCount(0)

    // Dependency install risk also asks.
    await page.keyboard.type('npm install express')
    await page.keyboard.press('Enter')
    await expect(dialog).toBeVisible()
    await dialog.getByRole('button', { name: 'Izinkan', exact: true }).click()
    await expect(dialog).toHaveCount(0)

    // A project deny rule refuses rm without any dialog (doc §3 #1).
    await page.getByRole('button', { name: 'Pengaturan', exact: true }).click()
    const settings = page.getByRole('dialog', { name: 'Pengaturan' })
    await settings.getByRole('button', { name: 'Izin', exact: true }).click()
    const projectRules = settings.getByRole('region', { name: 'Aturan proyek' })
    await projectRules.getByRole('textbox', { name: 'Pola' }).fill('rm *')
    await projectRules.getByRole('combobox', { name: 'Keputusan' }).selectOption({ label: 'Tolak' })
    await projectRules.getByRole('button', { name: 'Tambah aturan' }).click()
    await expect(projectRules.getByText('rm *')).toBeVisible()
    await evidence(page, 'e1_permissions_id')
    await settings.getByRole('button', { name: 'Tutup pengaturan' }).click()

    await screen.click()
    await page.keyboard.type('rm -rf x')
    await page.keyboard.press('Enter')
    await expect(dialog).toHaveCount(0)
    state = await gateState(page)
    expect(state.denied).toContain('rm -rf x')
    expect(state.executed).not.toContain('rm -rf x')

    // Audit panel shows the records; Ekspor log writes every action in order (doc §3 #4).
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Log Audit' }).click()
    await expect(page.locator('#audit-content ol li').first()).toBeVisible()
    await page.getByRole('button', { name: 'Ekspor log' }).click()
    await expect(page.getByText('Log diekspor ke')).toBeVisible()
    await evidence(page, 'e1_audit_panel_id')

    const final = await gateState(page)
    const exported = final.exportLines.map((line) => JSON.parse(line) as GateAuditRow)
    expect(exported.map((row) => row.seq)).toEqual(
      [...exported.map((row) => row.seq)].sort((a, b) => a - b),
    )
    const trail = exported.map((row) => `${row.action}:${row.target}:${row.decision}`)
    expect(trail[0]).toBe('command:npm test:allow')
    expect(trail).toContain('command:rm -rf build:ask')
    expect(trail).toContain('approval:rm -rf build:deny')
    expect(trail).toContain('command:git push origin main:ask')
    expect(trail).toContain('approval:git push origin main:allow')
    expect(trail).toContain('command:npm install express:ask')
    expect(trail).toContain('approval:npm install express:allow')
    expect(trail).toContain('command:rm -rf x:deny')
    expect(trail[trail.length - 1]).toBe('command:rm -rf x:deny')
  })

  test('a project deny rule refuses a write outside the allowed set and records it (doc §3 #1 tulis di luar proyek)', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(gateScenario())
    await page.goto('/')

    // Project write rule: notes.txt is denied for the write action.
    await page.getByRole('button', { name: 'Pengaturan', exact: true }).click()
    const settings = page.getByRole('dialog', { name: 'Pengaturan' })
    await settings.getByRole('button', { name: 'Izin', exact: true }).click()
    const projectRules = settings.getByRole('region', { name: 'Aturan proyek' })
    await projectRules.getByRole('textbox', { name: 'Pola' }).fill('notes.txt')
    await projectRules.getByRole('combobox', { name: 'Jenis' }).selectOption({ label: 'Tulis' })
    await projectRules.getByRole('combobox', { name: 'Keputusan' }).selectOption({ label: 'Tolak' })
    await projectRules.getByRole('button', { name: 'Tambah aturan' }).click()
    await expect(projectRules.getByText('notes.txt')).toBeVisible()
    await settings.getByRole('button', { name: 'Tutup pengaturan' }).click()

    // A reviewed change proposal walks the dialog flow to the one-time apply.
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Gate session', exact: true }).click()
    await page
      .getByRole('checkbox', {
        name: 'Izinkan AI meminta baca hingga empat file proyek untuk tugas ini',
      })
      .check()
    await page
      .getByRole('checkbox', {
        name: 'Minta usulan perubahan untuk review saja — tidak menulis file',
      })
      .check()
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('Perbaiki notes')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    const accept = page.getByRole('button', { name: 'Terima proposal (belum Apply)' })
    await expect(accept).toBeVisible()
    await accept.click()
    await page.getByRole('button', { name: 'Periksa ulang snapshot (baca saja)' }).click()
    await expect(page.getByText(/Snapshot cocok/)).toBeVisible()
    await page.getByRole('button', { name: 'Minta izin Apply satu kali' }).click()
    await page.getByRole('button', { name: /Konfirmasi dan tulis file ini/ }).click()

    // The deny rule wins over the explicit confirm: nothing is written, audit records it.
    await expect(page.getByRole('alert').filter({ hasText: 'Izin akses ditolak' })).toBeVisible()
    await expect(page.getByText('Izin Apply ditolak')).toBeVisible()
    await evidence(page, 'e1_apply_denied_id')
    const state = await gateState(page)
    expect(state.applied).toEqual([])
    expect(state.audit).toContain('write:notes.txt:deny')
    expect(state.audit).not.toContain('write:notes.txt:allow')
  })
})

type PlanStepRow = { id: string; text: string; path: string | null; state: string }
type PlanContract = {
  writes: string[]
  decisions: boolean[]
  turnRequests: Record<string, unknown>[]
  plan: {
    planId: string
    sessionId: string
    turnId: string
    status: string
    steps: PlanStepRow[]
  }
}

function planScenario() {
  return () => {
    const project = { id: 'plan-project', name: 'Plan Project', path: '/synthetic/plan-fixture' }
    const session = {
      id: 'plan-session',
      title: 'Plan session',
      projectId: project.id,
      locale: 'id',
      backend: 'text',
      accessMode: 'read_only',
    }
    const state: PlanContract = {
      writes: [],
      decisions: [],
      turnRequests: [],
      plan: {
        planId: 'plan-1',
        sessionId: session.id,
        turnId: 'plan-turn',
        status: 'proposed',
        steps: [
          { id: 's1', text: 'Baca konfigurasi proyek', path: 'config.json', state: 'pending' },
          { id: 's2', text: 'Tambah fungsi pembantu', path: 'helper.ts', state: 'pending' },
          { id: 's3', text: 'Jalankan pemeriksaan', path: null, state: 'pending' },
        ],
      },
    }
    Reflect.set(window, 'planContract', state)
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [project], lastProjectId: project.id }
          case 'activate_recent':
            return project
          case 'list_sessions':
            return [session]
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'create_session':
            return session
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-text-only' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'start_turn':
            state.turnRequests.push(args)
            return { sessionId: session.id, turnId: 'plan-turn' }
          case 'poll_turn':
            return {
              events: [
                {
                  ...args,
                  sequence: 1,
                  kind: { type: 'text_delta', text: 'Rencana siap — tinjau langkah berikut.' },
                },
              ],
              outcome: {
                status: 'finished',
                turn: {
                  id: 'plan-turn',
                  sessionId: session.id,
                  ordinal: 1,
                  state: 'completed',
                  userText: 'Rapikan proyek',
                  assistantText: 'Rencana siap — tinjau langkah berikut.',
                  errorCode: null,
                },
              },
              plan: JSON.parse(JSON.stringify(state.plan)),
            }
          case 'acknowledge_turn':
            return
          case 'decide_project_read':
            return
          case 'decide_plan': {
            state.decisions.push(args.approve === true)
            state.plan.status = 'completed'
            state.plan.steps = state.plan.steps.map((step) => ({ ...step, state: 'done' }))
            return JSON.parse(JSON.stringify(state.plan))
          }
          case 'request_change_apply':
          case 'decide_change_apply':
            state.writes.push(command)
            throw { code: 'invalid_state' }
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

async function planState(page: Page) {
  return page.evaluate(() => {
    const state = Reflect.get(window, 'planContract') as {
      writes: string[]
      decisions: boolean[]
      turnRequests: Record<string, unknown>[]
    }
    return {
      writes: state.writes,
      decisions: state.decisions,
      planRequests: state.turnRequests.map((row) => row.requestPlan === true),
      readRequests: state.turnRequests.map((row) => row.requestProjectRead === true),
      reviewRequests: state.turnRequests.map((row) => row.requestChangeReview === true),
    }
  })
}

test.describe('plan mode (mock-native, not native planner)', () => {
  test('plan mode stays read-only and runs the checklist only after approval', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(planScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Plan session', exact: true }).click()
    await page
      .getByRole('checkbox', {
        name: 'Izinkan AI meminta baca hingga empat file proyek untuk tugas ini',
      })
      .check()
    await page
      .getByRole('checkbox', {
        name: 'Mode Rencana — riset read-only lalu rencana sebelum eksekusi',
      })
      .check()
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('Rapikan proyek')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()

    // The plan renders as a checklist while no write has been requested at all.
    const checklist = page.getByRole('list').filter({ hasText: 'Baca konfigurasi proyek' })
    await expect(checklist.getByRole('listitem')).toHaveCount(3)
    await expect(
      page.getByRole('checkbox', { name: 'Baca konfigurasi proyek', exact: true }),
    ).not.toBeChecked()
    await expect(
      page.getByRole('checkbox', { name: 'Jalankan pemeriksaan', exact: true }),
    ).not.toBeChecked()
    const before = await planState(page)
    expect(before.writes).toEqual([])
    expect(before.decisions).toEqual([])
    expect(before.planRequests).toEqual([true])
    expect(before.readRequests).toEqual([true])
    expect(before.reviewRequests).toEqual([false])

    // Approval is the only switch: execution runs and the checklist updates.
    await page.getByRole('button', { name: 'Setujui rencana', exact: true }).click()
    await expect(page.getByText('Rencana disetujui; eksekusi berjalan.')).toBeVisible()
    await expect(
      page.getByRole('checkbox', { name: 'Baca konfigurasi proyek', exact: true }),
    ).toBeChecked()
    await expect(
      page.getByRole('checkbox', { name: 'Tambah fungsi pembantu', exact: true }),
    ).toBeChecked()
    await expect(
      page.getByRole('checkbox', { name: 'Jalankan pemeriksaan', exact: true }),
    ).toBeChecked()
    const after = await planState(page)
    expect(after.decisions).toEqual([true])
    expect(after.writes).toEqual([])
  })
})

function checkpointScenario() {
  return (options: { gitRequired?: boolean } = {}) => {
    const project = { id: 'cp-project', name: 'Checkpoint Project', path: '/synthetic/cp-fixture' }
    const original = 'isi asli él \\n marker-akhir'
    const state = {
      file: 'konten hasil edit — belum dipulihkan',
      restoreCalls: [] as { snapshotId: string }[],
    }
    Reflect.set(window, 'checkpointContract', state)
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [project], lastProjectId: project.id }
          case 'activate_recent':
            return project
          case 'list_sessions':
            return []
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-text-only' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'list_directory':
            return {
              entries: [{ name: 'notes.txt', path: 'notes.txt', kind: 'file' }],
              truncated: false,
              skippedEntries: 0,
            }
          case 'read_text':
            return { path: 'notes.txt', bytes: state.file.length, content: state.file }
          case 'checkpoint_list':
            if (options.gitRequired) throw { code: 'git_required' }
            return [
              { id: 'snap-b', label: 'Apply notes.txt', timeMs: 1796900001000 },
              { id: 'snap-a', label: 'Apply main.rs', timeMs: 1796900000000 },
            ]
          case 'checkpoint_restore':
            state.restoreCalls.push({ snapshotId: String(args.snapshotId) })
            state.file = original
            return ['notes.txt']
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

test.describe('change-history checkpoints (mock-native, not native git)', () => {
  test('restore returns the exact snapshotted bytes through the history panel', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(checkpointScenario(), {})
    await page.goto('/')
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Berkas', exact: true }).click()
    await page.getByRole('button', { name: 'notes.txt', exact: true }).click()
    await expect(page.getByText('konten hasil edit — belum dipulihkan')).toBeVisible()

    // The restore button lives in the change-history panel, newest checkpoint first.
    await page.getByRole('tab', { name: 'Riwayat Perubahan', exact: true }).click()
    const items = page.getByRole('listitem')
    await expect(items).toHaveCount(2)
    await expect(items.first()).toContainText('Apply notes.txt')
    await expect(items.nth(1)).toContainText('Apply main.rs')
    await items.first().getByRole('button', { name: 'Pulihkan', exact: true }).click()
    await expect(page.getByText('File dipulihkan sesuai snapshot.')).toBeVisible()
    const state = await page.evaluate(() => {
      const contract = Reflect.get(window, 'checkpointContract') as {
        restoreCalls: { snapshotId: string }[]
      }
      return { restoreCalls: contract.restoreCalls }
    })
    expect(state.restoreCalls).toEqual([{ snapshotId: 'snap-b' }])

    // Reopening the file serves the restored bytes exactly as snapshotted.
    await page.getByRole('tab', { name: 'Berkas', exact: true }).click()
    await page.getByRole('button', { name: 'notes.txt', exact: true }).click()
    await expect(page.getByText('isi asli él \\n marker-akhir')).toBeVisible()
  })

  test('non-git folders show the clear fitur-butuh-git message', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(checkpointScenario(), { gitRequired: true })
    await page.goto('/')
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Riwayat Perubahan', exact: true }).click()
    await expect(page.getByRole('alert')).toHaveText(
      'Fitur ini membutuhkan Git pada folder proyek ini.',
    )
    await expect(page.getByRole('button', { name: 'Pulihkan', exact: true })).toHaveCount(0)
  })
})

type ReviewContract = {
  turnRequests: Record<string, unknown>[]
  memoryLoads: number
  memorySaves: number
  gitCalls: { command: string; args: Record<string, unknown> }[]
  prUrl: string
}

function reviewScenario() {
  return () => {
    const project = { id: 'rv-project', name: 'Review Project', path: '/synthetic/review-fixture' }
    const session = {
      id: 'rv-session',
      title: 'Review session',
      projectId: project.id,
      locale: 'id',
      backend: 'text',
      accessMode: 'read_only',
    }
    const state: ReviewContract = {
      turnRequests: [],
      memoryLoads: 0,
      memorySaves: 0,
      gitCalls: [],
      prUrl: 'https://github.com/contoh/proyek/pull/42',
    }
    Reflect.set(window, 'reviewContract', state)
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [project], lastProjectId: project.id }
          case 'activate_recent':
            return project
          case 'list_sessions':
            return [session]
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'create_session':
            return session
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-text-only' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'command_pending':
            return []
          case 'project_changes':
            return {
              status: ' M notes.txt',
              diffUnavailable: false,
              diff: [
                'diff --git a/notes.txt b/notes.txt',
                '--- a/notes.txt',
                '+++ b/notes.txt',
                '@@ -1,2 +1,2 @@',
                '-isi asli',
                '+isi baru lebih panjang dari sebelumnya',
                ' tetap ada',
              ].join('\n'),
            }
          case 'memory_load':
            state.memoryLoads += 1
            return {
              path: 'TRULEK.md',
              content: 'Aturan proyek:\n- jangan ubah berkas rahasia.txt',
            }
          case 'memory_save':
            state.memorySaves += 1
            return
          case 'git_branch':
          case 'git_commit':
          case 'git_push':
          case 'pr_create':
            state.gitCalls.push({ command, args })
            if (command === 'git_commit') return 'sha123abc'
            if (command === 'pr_create') return state.prUrl
            return
          case 'start_turn':
            state.turnRequests.push(args)
            return { sessionId: session.id, turnId: 'rv-turn' }
          case 'poll_turn': {
            const request = state.turnRequests[state.turnRequests.length - 1] ?? {}
            const turnText = String(request.text ?? '')
            const memory = String(request.memory ?? '')
            let reply = 'Baik, saya lanjutkan.'
            if (memory.includes('jangan ubah berkas')) {
              reply = 'Saya tidak menyentuh rahasia.txt sesuai aturan proyek.'
            }
            if (turnText.includes('Review comments on the diff')) {
              const block = turnText.split('Review comments on the diff')[1] ?? ''
              const line = block.split('\n').find((row) => row.startsWith('- ')) ?? ''
              const comment = line.split(': ').pop() ?? ''
              reply = `Komentar diterapkan: ${comment}`
            }
            return {
              events: [
                {
                  ...args,
                  sequence: 1,
                  kind: { type: 'text_delta', text: reply },
                },
              ],
              outcome: {
                status: 'finished',
                turn: {
                  id: 'rv-turn',
                  sessionId: session.id,
                  ordinal: 1,
                  state: 'completed',
                  userText: String(request.text ?? ''),
                  assistantText: reply,
                  errorCode: null,
                },
              },
            }
          }
          case 'acknowledge_turn':
            return
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

async function reviewState(page: Page) {
  return page.evaluate(() => {
    const state = Reflect.get(window, 'reviewContract') as ReviewContract
    return {
      turnTexts: state.turnRequests.map((row) => String(row.text ?? '')),
      memories: state.turnRequests.map((row) => String(row.memory ?? '')),
      memoryLoads: state.memoryLoads,
      gitCalls: state.gitCalls,
    }
  })
}

test.describe('full review loop (mock-native, not native git)', () => {
  test('diff → comment → commit → PR in one pass', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(reviewScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Review session', exact: true }).click()
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Perubahan', exact: true }).click()

    // 1. Comment on a diff line; the comment anchors under its line.
    await page
      .getByRole('button', { name: '+isi baru lebih panjang dari sebelumnya', exact: true })
      .click()
    await page.getByRole('textbox', { name: 'Komentar untuk baris ini' }).fill('buat lebih pendek')
    await page.getByRole('button', { name: 'Tambahkan komentar', exact: true }).click()
    await expect(page.getByText('buat lebih pendek', { exact: true })).toBeVisible()

    // 2. The next turn receives the comment as context and reacts to it.
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('tolong perbaiki')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(page.getByText('Komentar diterapkan: buat lebih pendek')).toBeVisible()
    await expect(page.getByText('buat lebih pendek', { exact: true })).toHaveCount(0)

    // 3. Branch and commit from the UI; an empty commit message is refused.
    const commitButton = page.getByRole('button', { name: 'Buat commit', exact: true })
    await expect(commitButton).toBeDisabled()
    await page.getByRole('textbox', { name: 'Nama branch' }).fill('fitur/review')
    await page.getByRole('button', { name: 'Buat branch', exact: true }).click()
    await expect(page.getByText('Branch dibuat.')).toBeVisible()
    await page.getByRole('textbox', { name: 'Pesan commit' }).fill('perbaiki sesuai komentar')
    await expect(commitButton).toBeEnabled()
    await commitButton.click()
    await expect(page.getByText('Commit dibuat: sha123abc')).toBeVisible()

    // 4. Buka PR calls the remote seam and shows the PR URL. Merge stays out.
    await page.getByRole('textbox', { name: 'Judul PR' }).fill('Perbaikan review')
    await page.getByRole('button', { name: 'Buka PR', exact: true }).click()
    await expect(
      page.getByText('PR dibuat: https://github.com/contoh/proyek/pull/42'),
    ).toBeVisible()

    const state = await reviewState(page)
    expect(state.turnTexts[0]).toContain('buat lebih pendek')
    expect(state.memories[0]).toContain('jangan ubah berkas rahasia.txt')
    expect(state.gitCalls).toEqual([
      { command: 'git_branch', args: { projectId: 'rv-project', name: 'fitur/review' } },
      {
        command: 'git_commit',
        args: { projectId: 'rv-project', message: 'perbaiki sesuai komentar' },
      },
      {
        command: 'pr_create',
        args: {
          projectId: 'rv-project',
          title: 'Perbaikan review',
          body: '',
          base: '',
        },
      },
    ])
  })

  test('project memory is read automatically and steers the turn', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(reviewScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Review session', exact: true }).click()

    // Loaded without any user input: the Memori Proyek tab already shows the rules.
    await expect.poll(async () => (await reviewState(page)).memoryLoads).toBeGreaterThan(0)
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Memori Proyek', exact: true }).click()
    await expect(page.getByRole('textbox', { name: 'Memori Proyek' })).toHaveValue(
      'Aturan proyek:\n- jangan ubah berkas rahasia.txt',
    )

    // The rules ride with the turn and the agent follows them.
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('rapikan proyek')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(
      page.getByText('Saya tidak menyentuh rahasia.txt sesuai aturan proyek.'),
    ).toBeVisible()
    const state = await reviewState(page)
    expect(state.memories[0]).toContain('jangan ubah berkas rahasia.txt')
    expect(state.turnTexts[0]).toBe('rapikan proyek')
  })

  test('an empty commit message is rejected before Git runs', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(reviewScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Review session', exact: true }).click()
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Perubahan', exact: true }).click()
    const commitButton = page.getByRole('button', { name: 'Buat commit', exact: true })
    await expect(commitButton).toBeDisabled()
    await page.getByRole('textbox', { name: 'Pesan commit' }).fill('   ')
    await expect(commitButton).toBeDisabled()
    const state = await reviewState(page)
    expect(state.gitCalls).toEqual([])
  })
})

function worktreeScenario() {
  return () => {
    const project = {
      id: 'wt-project',
      name: 'Proyek Utama',
      path: '/kerja/proyek-utama',
    }
    const worktreeProject = {
      id: 'wt-review',
      name: 'review',
      path: '/data/worktrees/key/review',
    }
    const session = {
      id: 'wt-session',
      title: 'Sesi worktree',
      projectId: project.id,
      locale: 'id',
      backend: 'text',
      accessMode: 'read_only',
    }
    const state = { worktrees: [] as Record<string, unknown>[] }
    Reflect.set(window, 'worktreeContract', state)
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [project], lastProjectId: project.id }
          case 'activate_recent':
            return project
          case 'list_sessions':
            return [session]
          case 'list_turns':
            return []
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-worktree-model' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'pending_turns':
            return []
          case 'command_pending':
            return []
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'list_directory':
            return {
              entries: [{ name: 'notes.txt', path: 'notes.txt', kind: 'file' }],
              truncated: false,
              skippedEntries: 0,
            }
          case 'project_changes':
            return args.projectId === worktreeProject.id
              ? {
                  status: ' M kerja.txt',
                  diffUnavailable: false,
                  diff: [
                    'diff --git a/kerja.txt b/kerja.txt',
                    '--- a/kerja.txt',
                    '+++ b/kerja.txt',
                    '@@ -1 +1 @@',
                    '-isi awal',
                    '+isi di worktree review',
                  ].join('\n'),
                }
              : {
                  status: ' M notes.txt',
                  diffUnavailable: false,
                  diff: [
                    'diff --git a/notes.txt b/notes.txt',
                    '--- a/notes.txt',
                    '+++ b/notes.txt',
                    '@@ -1 +1 @@',
                    '-isi awal',
                    '+isi di proyek utama',
                  ].join('\n'),
                }
          case 'worktree_list':
            return state.worktrees
          case 'worktree_add': {
            const name = String(args.name ?? '')
            const info = {
              name,
              path: `/data/worktrees/key/${name}`,
              branch: `trulek/${name}`,
              head: 'a1b2c3d4e5f6a1b2c3d4e5f6a1b2c3d4e5f6a1b2',
            }
            state.worktrees = [...state.worktrees, info]
            return info
          }
          case 'worktree_open':
            return worktreeProject
          case 'worktree_remove':
            state.worktrees = state.worktrees.filter((row) => row.name !== args.name)
            return
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

test.describe('worktree isolation (mock-native, not native git)', () => {
  test('each worktree keeps its own git status', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(worktreeScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()
    await page.locator('.right-toggle').click()
    await page.getByRole('tab', { name: 'Perubahan', exact: true }).click()
    await expect(page.locator('#changes-content')).toContainText('isi di proyek utama')

    // Create an isolated checkout and open it as its own project.
    await page.getByRole('tab', { name: 'Worktree', exact: true }).click()
    await page.getByRole('textbox', { name: 'Nama worktree' }).fill('review')
    await page.getByRole('button', { name: 'Buat worktree', exact: true }).click()
    await expect(page.getByText('trulek/review')).toBeVisible()
    await page.getByRole('button', { name: 'Buka sebagai proyek', exact: true }).click()

    // The opened worktree carries its own isolated git status.
    await page.getByRole('tab', { name: 'Perubahan', exact: true }).click()
    await expect(page.locator('#changes-content')).toContainText('isi di worktree review')
    await expect(page.locator('#changes-content')).not.toContainText('isi di proyek utama')

    // Back in the main project its status is untouched by the worktree.
    await page.locator('.projects button').filter({ hasText: 'Proyek Utama' }).click()
    await expect(page.locator('#changes-content')).toContainText('isi di proyek utama')
    await expect(page.locator('#changes-content')).not.toContainText('isi di worktree review')

    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
  })
})

function notificationScenario() {
  return () => {
    const created: { title: string; body?: string }[] = []
    const state = {
      created,
      permissionRequests: 0,
      showCommand: false,
      starts: 0,
      ticket: { sessionId: 'nt-session', turnId: '' },
    }
    Reflect.set(window, 'notificationContract', state)
    Reflect.set(window, 'isTauri', true)
    class StubNotification {
      static permission = 'granted'
      static requestPermission = () => {
        state.permissionRequests += 1
        return Promise.resolve('granted')
      }
      constructor(title: string, options?: { body?: string }) {
        created.push({ title, body: options?.body })
      }
    }
    ;(window as unknown as { Notification: unknown }).Notification = StubNotification
    // The task must keep running and notify while the tab is not focused.
    Object.defineProperty(document, 'hidden', { value: true, configurable: true })
    Object.defineProperty(document, 'visibilityState', {
      value: 'hidden',
      configurable: true,
    })
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [], lastProjectId: null }
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-notify-model' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'list_sessions':
            return [
              {
                id: 'nt-session',
                title: 'Sesi notifikasi',
                projectId: null,
                locale: 'id',
                backend: 'text',
                accessMode: 'read_only',
              },
            ]
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'command_pending':
            return state.showCommand
              ? [
                  {
                    id: 'cmd-1',
                    terminalId: 'term-1',
                    command: 'rm -rf build',
                    ruleId: null,
                  },
                ]
              : []
          case 'command_decide':
            state.showCommand = false
            return true
          case 'start_turn':
            state.starts += 1
            state.showCommand = true
            state.ticket = { sessionId: 'nt-session', turnId: `nt-${state.starts}` }
            return state.ticket
          case 'poll_turn': {
            const ticket = state.ticket
            return {
              events: [
                {
                  ...ticket,
                  sequence: 1,
                  kind: { type: 'text_delta', text: 'selesai' },
                },
              ],
              outcome: {
                status: 'finished',
                turn: {
                  id: ticket.turnId,
                  sessionId: ticket.sessionId,
                  ordinal: state.starts,
                  state: 'completed',
                  userText: `tugas ${state.starts}`,
                  assistantText: 'Selesai tersembunyi',
                  errorCode: null,
                },
              },
            }
          }
          case 'acknowledge_turn':
            return
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

test.describe('os notifications (stubbed Notification, never real)', () => {
  test('notify on finish and on pending approval, and the settings toggle cuts them off', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(notificationScenario())
    await page.goto('/')
    expect(await page.evaluate(() => document.hidden)).toBe(true)

    // The OS notification toggle lives in Settings and is off by default.
    await page.getByRole('button', { name: 'Pengaturan', exact: true }).click()
    const modal = page.getByRole('dialog', { name: 'Pengaturan' })
    await modal.getByRole('button', { name: 'Umum', exact: true }).click()
    await modal.getByRole('switch', { name: 'Notifikasi tugas' }).check()
    await modal.getByRole('button', { name: 'Tutup pengaturan' }).click()

    // A turn that finishes while the tab is hidden notifies once, and a command
    // waiting for approval notifies too; either notification can land first.
    await page.locator('.left-toggle').click()
    await page.getByRole('button', { name: 'Sesi notifikasi', exact: true }).click()
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('tugas 1')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(page.getByText('Selesai tersembunyi')).toBeVisible()
    const dialog = page.getByRole('dialog', { name: 'Persetujuan perintah' })
    await expect(dialog).toBeVisible()
    await expect
      .poll(() => page.evaluate(() => Reflect.get(window, 'notificationContract').created.length))
      .toBeGreaterThanOrEqual(2)
    const titles = await page.evaluate(() =>
      Reflect.get(window, 'notificationContract').created.map(
        (row: { title: string }) => row.title,
      ),
    )
    expect([...titles].sort()).toEqual(['Menunggu persetujuan Anda', 'Tugas selesai'])
    expect(
      await page.evaluate(() => Reflect.get(window, 'notificationContract').permissionRequests),
    ).toBe(1)
    await dialog.getByRole('button', { name: 'Izinkan', exact: true }).click()

    // The toggle off in Settings silences both kinds again.
    await page.getByRole('button', { name: 'Pengaturan', exact: true }).click()
    await modal.getByRole('button', { name: 'Umum', exact: true }).click()
    await modal.getByRole('switch', { name: 'Notifikasi tugas' }).uncheck()
    await modal.getByRole('button', { name: 'Tutup pengaturan' }).click()
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('tugas 2')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(page.getByText('Selesai tersembunyi')).toHaveCount(2)
    await page.getByRole('dialog', { name: 'Persetujuan perintah' }).waitFor()
    await page.waitForTimeout(1200)
    expect(
      await page.evaluate(() => Reflect.get(window, 'notificationContract').created.length),
    ).toBe(2)
    await page
      .getByRole('dialog', { name: 'Persetujuan perintah' })
      .getByRole('button', { name: 'Tolak', exact: true })
      .click()
  })
})

function parallelScenario() {
  return () => {
    const state = {
      finish: false,
      polls: {} as Record<string, number>,
      starts: [] as string[],
    }
    Reflect.set(window, 'parallelContract', state)
    Reflect.set(window, 'isTauri', true)
    Reflect.set(window, '__TAURI_INTERNALS__', {
      invoke: async (command: string, args: Record<string, unknown> = {}) => {
        switch (command) {
          case 'snapshot':
            return { locale: 'id', projects: [], lastProjectId: null }
          case 'provider_status':
            return {
              config: { preset: 'open_ai', model: 'synthetic-parallel-model' },
              liveEnabled: true,
              blocked: false,
              closed: false,
              pendingTickets: 0,
              recoveredTurns: 0,
            }
          case 'list_sessions':
            return [
              {
                id: 's1',
                title: 'Sesi Alpha',
                projectId: null,
                locale: 'id',
                backend: 'text',
                accessMode: 'read_only',
              },
              {
                id: 's2',
                title: 'Sesi Beta',
                projectId: null,
                locale: 'id',
                backend: 'text',
                accessMode: 'read_only',
              },
            ]
          case 'list_turns':
            return []
          case 'pending_turns':
            return []
          case 'get_activity':
            return []
          case 'clear_activity':
            return
          case 'command_pending':
            return []
          case 'start_turn': {
            const sessionId = String(args.sessionId ?? '')
            state.starts.push(sessionId)
            state.polls[sessionId] = 0
            return { sessionId, turnId: `${sessionId}-turn` }
          }
          case 'poll_turn': {
            const sessionId = String(args.sessionId ?? '')
            const label = sessionId === 's1' ? 'Balasan ALPHA' : 'Balasan BETA'
            state.polls[sessionId] = (state.polls[sessionId] ?? 0) + 1
            const ticket = { sessionId, turnId: `${sessionId}-turn` }
            return {
              events: [
                {
                  ...ticket,
                  sequence: 1,
                  kind: { type: 'text_delta', text: label },
                },
              ],
              outcome: state.finish
                ? {
                    status: 'finished',
                    turn: {
                      id: ticket.turnId,
                      sessionId,
                      ordinal: 1,
                      state: 'completed',
                      userText: sessionId === 's1' ? 'tugas alpha' : 'tugas beta',
                      assistantText: label,
                      errorCode: null,
                    },
                  }
                : null,
            }
          }
          case 'acknowledge_turn':
            return
          default:
            throw { code: 'unavailable' }
        }
      },
    })
  }
}

test.describe('parallel sessions (mock-native, not live inference)', () => {
  test('two simultaneous turns never leak text or status into each other', async ({ page }) => {
    await page.setViewportSize({ width: 1568, height: 940 })
    await page.addInitScript(parallelScenario())
    await page.goto('/')
    await page.locator('.left-toggle').click()

    // Both sessions run at the same time; the list shows per-session status.
    await page.getByRole('button', { name: 'Sesi Alpha', exact: true }).click()
    await page.getByRole('textbox', { name: 'Draf pesan' }).fill('tugas alpha')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(page.getByText('Balasan ALPHA')).toBeVisible()
    await page.getByRole('button', { name: 'Sesi Beta', exact: true }).click()
    const draft = page.getByRole('textbox', { name: 'Draf pesan' })
    await expect(draft).toHaveValue('')
    await draft.fill('tugas beta')
    await page.getByRole('button', { name: 'Kirim pesan', exact: true }).click()
    await expect(page.getByText('Balasan BETA')).toBeVisible()
    const alphaBadge = page
      .locator('.session-row', { hasText: 'Sesi Alpha' })
      .locator('.session-status')
    const betaBadge = page
      .locator('.session-row', { hasText: 'Sesi Beta' })
      .locator('.session-status')
    await expect(alphaBadge).toHaveText('Berjalan…')
    await expect(betaBadge).toHaveText('Berjalan…')

    // Focused session streams its own text; the sibling's stays out of view.
    await expect(page.locator('body')).not.toContainText('Balasan ALPHA')
    await expect(page.locator('.live-turn')).toContainText('Balasan BETA')

    // Each finished turn lands in its own session only.
    await page.evaluate(() => {
      Reflect.get(window, 'parallelContract').finish = true
    })
    await expect(alphaBadge).toHaveText('Selesai')
    await expect(betaBadge).toHaveText('Selesai')
    await page.getByRole('button', { name: 'Sesi Alpha', exact: true }).click()
    await expect(page.getByText('Balasan ALPHA')).toBeVisible()
    await expect(page.locator('body')).not.toContainText('Balasan BETA')
    await page.getByRole('button', { name: 'Sesi Beta', exact: true }).click()
    await expect(page.getByText('Balasan BETA')).toBeVisible()
    await expect(page.locator('body')).not.toContainText('Balasan ALPHA')

    expect(
      (await new AxeBuilder({ page }).withTags(['wcag2a', 'wcag2aa', 'wcag21aa']).analyze())
        .violations,
    ).toEqual([])
  })
})
