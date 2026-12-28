import { createHash } from 'node:crypto';
import { readFileSync } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

import { expect, test, type Locator, type Page } from '@playwright/test';

const IMAGE = fileURLToPath(new URL('../../fixtures/reference/chart-0.png', import.meta.url));
const FOX = fileURLToPath(new URL('../../fixtures/pixel-art/fox.png', import.meta.url));
const RESAMPLED_FOX = fileURLToPath(
  new URL('../../fixtures/pixel-art/fox-resampled.jpg', import.meta.url)
);
const FOX_SVG = fileURLToPath(new URL('../../fixtures/pixel-art/fox.svg', import.meta.url));
const BADGE_SVG = fileURLToPath(new URL('../../fixtures/svg/badge.svg', import.meta.url));
const ROUND_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="60mm" viewBox="0 0 80 60">' +
  '<circle cx="40" cy="30" r="25" fill="#1d2f5c"/></svg>';
const WIDE_SVG =
  '<svg xmlns="http://www.w3.org/2000/svg" width="80mm" height="60mm" viewBox="0 0 80 60">' +
  '<rect width="80" height="60" fill="#1d2f5c"/></svg>';
const OPEN_BUSY = 'Wait for the current file to finish opening or saving, then try again.';

/** Fails the test on any console error, content security policy violations included. */
function watchForProblems(page: Page): string[] {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(message.text());
  });
  page.on('pageerror', (error) => problems.push(error.message));
  return problems;
}

async function openFittedPicture(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Choose artwork…' }).click();
  await (await chooser).setFiles(IMAGE);
}

/** Most workspace tests use a fixed tile side so an edit to that field is observable. */
async function openPicture(page: Page): Promise<void> {
  await openFittedPicture(page);
  await choosePerPixel(page);
}

async function choosePerPixel(page: Page): Promise<void> {
  await openSection(settings(page), 'Tile sizing');
  await settings(page).getByRole('button', { name: 'Per pixel', exact: true }).click();
}

const projectTitle = (page: Page, title: string) =>
  page.getByRole('banner').getByText(title, { exact: true });
const projectButton = (page: Page) =>
  page.getByRole('banner').getByRole('button', { name: 'Projects', exact: true });
const printerButton = (page: Page) =>
  page.getByRole('banner').getByRole('button', { name: 'Printer setup', exact: true });
const exportButton = (page: Page) =>
  page.getByRole('banner').getByRole('button', { name: 'Export', exact: true });
const backToWorkbench = (page: Page) =>
  page.getByRole('banner').getByRole('button', { name: 'Back to the workbench', exact: true });

async function openText(page: Page): Promise<void> {
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Type text', exact: true }).click();
  await expect(projectTitle(page, 'Text stencil')).toBeVisible();
  if (await artwork(page).isVisible()) await openSection(artwork(page), 'Artwork');
}

async function openProjectActions(page: Page): Promise<void> {
  await projectButton(page).click();
}

async function downloadProject(page: Page) {
  const file = page.waitForEvent('download');
  await openProjectActions(page);
  await page
    .getByRole('dialog', { name: 'Projects', exact: true })
    .getByRole('button', { name: 'Download project', exact: true })
    .click();
  return file;
}

async function changeBed(page: Page, width: string, depth: string): Promise<void> {
  const setup = await openPrinter(page);
  await setup
    .getByRole('combobox', { name: 'Printer profile' })
    .selectOption({ label: 'Custom bed' });
  await setup.getByLabel('Bed width (mm)').fill(width);
  await setup.getByLabel('Bed depth (mm)').fill(depth);
  await setup.getByRole('button', { name: 'Apply to project' }).click();
}

const workspaceReady = (page: Page) => expect(projectButton(page)).toBeEnabled();
const saved = (page: Page) =>
  expect(page.getByText('Saved in this browser', { exact: true })).toBeVisible();
const settings = (page: Page) => page.getByRole('region', { name: 'Settings', exact: true });
const bench = (page: Page) => page.getByRole('main');
const artwork = (page: Page) => page.getByRole('region', { name: 'Artwork & paints', exact: true });
const artworkPaints = (page: Page) => openSection(artwork(page), 'Paints');
/** The canvas bar's views, or for Top and 3D the on-canvas orientation widget. */
const viewButton = (page: Page, name: string) =>
  bench(page)
    .getByRole('group', {
      name: name === 'Top' || name === '3D' ? 'View angle' : 'View',
      exact: true
    })
    .getByRole('button', { name, exact: true });

async function openSection(panel: Locator, name: string): Promise<void> {
  const button = panel.getByRole('heading', { name, exact: true }).getByRole('button');
  if ((await button.getAttribute('aria-expanded')) === 'false') await button.click();
}

test('the sidebar collapses together and both panels stay reachable at phone widths', async ({
  page
}) => {
  await page.setViewportSize({ width: 1200, height: 780 });
  await page.goto('/');
  await openPicture(page);
  const sidebar = page.getByRole('complementary', { name: 'Workspace sidebar' });
  await expect(sidebar.getByRole('region', { name: 'Settings', exact: true })).toBeVisible();
  await expect(
    sidebar.getByRole('region', { name: 'Artwork & paints', exact: true })
  ).toBeVisible();
  await sidebar.getByRole('button', { name: 'Collapse sidebar' }).press('Enter');
  const expand = sidebar.getByRole('button', { name: 'Expand sidebar' });
  await expect(expand).toHaveAttribute('aria-expanded', 'false');
  await expect(expand).toBeFocused();
  await expect(artwork(page)).toBeHidden();
  await expect(settings(page)).toBeHidden();
  await expect(bench(page)).toBeVisible();

  await page.setViewportSize({ width: 390, height: 844 });
  const panels = page.getByRole('navigation', { name: 'Workspace panels' });
  await panels.getByRole('button', { name: 'Artwork & paints' }).click();
  await expect(artwork(page)).toBeVisible();
  await expect(settings(page)).toBeHidden();
  await panels.getByRole('button', { name: 'Settings' }).click();
  await expect(settings(page)).toBeVisible();
  await expect(artwork(page)).toBeHidden();
  await panels.getByRole('button', { name: 'Canvas' }).click();
  await expect(bench(page)).toBeVisible();
  await expect(sidebar).toBeHidden();
});

async function showView(page: Page, name: string): Promise<void> {
  await viewButton(page, name).click();
}

async function showBedTop(page: Page): Promise<void> {
  await showView(page, 'Print bed');
  await showView(page, 'Top');
}

const addPrint = (page: Page) =>
  bench(page).getByRole('button', { name: 'Add to print', exact: true });
const addBridge = (page: Page) =>
  bench(page).getByRole('button', { name: 'Add bridge', exact: true });

test('the desktop sidebar fits all its artwork sizing choices in dark mode', async ({ page }) => {
  await page.setViewportSize({ width: 1200, height: 780 });
  await page.emulateMedia({ colorScheme: 'dark' });
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await openSection(settings(page), 'Artwork size');
  const sizes = settings(page).getByRole('group', { name: 'Artwork size' });
  await expect(sizes.getByRole('button')).toHaveCount(5);
  await expect(sizes.getByRole('button', { name: 'Own size' })).toHaveText('Own size');
  const width = sizes.getByRole('button', { name: 'Width', exact: true });
  await expect(width.locator('svg')).toBeVisible();
  await expect(width).toHaveAttribute('title', /set the artwork width/i);
  expect(await sizes.evaluate((element) => element.scrollWidth)).toBeLessThanOrEqual(
    await sizes.evaluate((element) => element.clientWidth)
  );
  await expect(page.getByRole('banner').getByText('Working on:', { exact: true })).toBeVisible();
  await expect(projectButton(page).getByText('Projects')).toBeVisible();
  await expect(viewButton(page, 'Colour separation')).toBeVisible();
  await expect(viewButton(page, 'Spray preview')).toBeVisible();
});

test('Fit to bed keeps the fox grid and paints after a printer change', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the fox' }).click();
  const grid = page.getByRole('img', { name: 'The chart, 22 by 22 tiles' });
  await expect(grid).toBeVisible();
  const before = await grid.getAttribute('src');
  await artworkPaints(page);
  const paintNames = () =>
    artwork(page)
      .getByRole('button', { name: /^Paint \d+,/ })
      .evaluateAll((buttons) =>
        buttons.map((button) => button.getAttribute('aria-label')?.split(',').slice(0, 2))
      );
  const paints = await paintNames();
  expect(paints.length).toBeGreaterThan(1);
  await changeBed(page, '84', '73');
  await expect(grid).not.toHaveAttribute('src', before ?? '');
  expect(await paintNames()).toEqual(paints);
  await showBedTop(page);
  await expect(
    bench(page).getByRole('region', { name: 'Print-bed fit' }).getByText('Fits as drawn')
  ).toBeVisible();
});

test('Fit to bed warns when a small bed leaves tiles too small to paint through', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await expect(page.getByRole('img', { name: 'The chart, 22 by 22 tiles' })).toBeVisible();
  await openSection(settings(page), 'Tile sizing');
  const warning = settings(page).getByText(/^Tiles under 2 mm are hard to paint through\./);
  await expect(warning).toBeHidden();
  // 22 pixels on a 50 mm bed make tiles of about 1.4 mm.
  await changeBed(page, '50', '50');
  await expect(warning).toContainText('try Resample with tiles of 2 mm or more.');
  await settings(page).getByRole('button', { name: 'Resample', exact: true }).click();
  await expect(warning).toBeHidden();
});

test('pixel art resampled to an odd size as a JPEG keeps its own grid', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Choose artwork…' }).click();
  await (await chooser).setFiles(RESAMPLED_FOX);
  await expect(page.getByRole('img', { name: 'The chart, 22 by 22 tiles' })).toBeVisible();
  await expect(page.getByText('22 × 22 tiles · 484 in all · 4 paints')).toBeVisible();
  await choosePerPixel(page);
  await expect(
    settings(page).getByText('The picture reads as 22 × 22 pixels', { exact: false })
  ).toBeVisible();
});

async function expectView(page: Page, name: string): Promise<void> {
  await expect(viewButton(page, name)).toHaveAttribute('aria-pressed', 'true');
}

async function startNew(page: Page): Promise<void> {
  await openProjectActions(page);
  await page
    .getByRole('dialog', { name: 'Projects', exact: true })
    .getByRole('button', { name: 'New project', exact: true })
    .click();
}

async function pickTheme(page: Page, name: 'Dark' | 'System'): Promise<void> {
  await page.getByRole('button', { name: 'Theme', exact: true }).click();
  await page
    .getByRole('group', { name: 'Theme', exact: true })
    .getByRole('button', { name, exact: true })
    .click();
}

async function projects(page: Page, current?: string) {
  if (current) await expect(projectTitle(page, current)).toBeVisible();
  await openProjectActions(page);
  return page.getByRole('dialog', { name: 'Projects', exact: true });
}

async function renameProject(page: Page, title: string): Promise<void> {
  await openProjectActions(page);
  await page.getByRole('button', { name: 'Rename…' }).click();
  await page.getByRole('textbox', { name: 'Project name' }).fill(title);
  await page.getByRole('button', { name: 'Save name' }).click();
  await saved(page);
}

async function backups(page: Page, current?: string) {
  await (
    await projects(page, current)
  )
    .getByRole('button', { name: 'Back up or restore…' })
    .click();
  return page.getByRole('dialog', { name: 'Back up or restore' });
}

async function importBackup(page: Page, buffer: Buffer): Promise<void> {
  await page.getByLabel('Workspace backup file').setInputFiles({
    name: 'workspace.json',
    mimeType: 'application/json',
    buffer
  });
}

async function restorePrinterProfiles(
  page: Page,
  names: readonly string[],
  [widthMm, depthMm]: readonly [number, number]
): Promise<void> {
  await backups(page);
  await importBackup(
    page,
    Buffer.from(
      JSON.stringify({
        stencilator_workspace: 1,
        projects: [],
        profiles: names.map((name) => ({ id: name, revision: 1, name, widthMm, depthMm })),
        preferences: { defaults: {}, theme: 'auto', defaultProfileId: null }
      })
    )
  );
  await page.getByRole('button', { name: 'Import backup' }).click();
  await expect(page.getByText('Workspace imported.')).toBeVisible();
  await page.keyboard.press('Escape');
}

async function openPrinter(page: Page) {
  await printerButton(page).click();
  return page.getByRole('dialog', { name: 'Printer setup' });
}

async function managePrinters(page: Page): Promise<void> {
  await printerButton(page).click();
  const manage = page.getByRole('button', { name: 'Manage printer profiles…', exact: true });
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await expect(profiles.or(manage)).toBeVisible();
  if (await manage.isVisible()) await manage.click();
}

async function expectPrinter(page: Page, size?: string, name?: string): Promise<void> {
  const setup = await openPrinter(page);
  if (size) await expect(setup.getByText(size, { exact: true })).toBeVisible();
  if (name)
    await expect(
      setup.getByRole('combobox', { name: 'Printer profile' }).locator('option:checked')
    ).toHaveText(name);
  await page.keyboard.press('Escape');
}

async function applyPrinter(page: Page, name: string): Promise<void> {
  const setup = await openPrinter(page);
  await setup.getByRole('combobox', { name: 'Printer profile' }).selectOption({ label: name });
  await setup.getByRole('button', { name: 'Apply to project' }).click();
  await saved(page);
}

async function removePrinter(page: Page, name: string): Promise<void> {
  await managePrinters(page);
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await profiles.getByRole('combobox', { name: 'Saved profiles' }).selectOption({ label: name });
  page.once('dialog', (prompt) => void prompt.accept());
  await profiles.getByRole('button', { name: 'Remove profile…' }).click();
  await expect(profiles.getByRole('option', { name, exact: true })).toHaveCount(0);
  await profiles.getByRole('button', { name: 'Close', exact: true }).click();
}

async function savedName(page: Page, click: () => Promise<void>): Promise<string> {
  const download = page.waitForEvent('download');
  await click();
  return (await download).suggestedFilename();
}

/** Holds one engine request so the test can resume it or simulate a failure. */
async function controlWorkerRequest(page: Page, kind: string) {
  await page.addInitScript((kind) => {
    let count = 0;
    let release: (() => void) | undefined;
    let reject: (() => void) | undefined;
    document.addEventListener('release-worker-request', () => {
      document.documentElement.removeAttribute('data-hold-worker-request');
      release?.();
      release = undefined;
      reject = undefined;
    });
    document.addEventListener('reject-worker-request', () => {
      document.documentElement.removeAttribute('data-hold-worker-request');
      reject?.();
      release = undefined;
      reject = undefined;
    });
    window.Worker = class extends Worker {
      override postMessage(
        message: { id?: number; request?: { kind?: string } },
        options: StructuredSerializeOptions | Transferable[] = []
      ): void {
        const forward = (): void => {
          if (Array.isArray(options)) super.postMessage(message, options);
          else super.postMessage(message, options);
        };
        const root = document.documentElement;
        const matches = message.request?.kind === kind;
        if (matches) root.dataset.workerRequestCount = String(++count);
        if (matches && root.dataset.holdWorkerRequest === 'next') {
          release = forward;
          reject = () => {
            this.dispatchEvent(
              new MessageEvent('message', {
                data: { id: message.id, ok: false, message: 'Test mesh request failed.' }
              })
            );
          };
          root.dataset.holdWorkerRequest = 'held';
        } else forward();
      }
    };
  }, kind);
  return {
    hold: () =>
      page.evaluate(() => {
        document.documentElement.dataset.holdWorkerRequest = 'next';
      }),
    held: () => expect(page.locator('html')).toHaveAttribute('data-hold-worker-request', 'held'),
    expectCount: (count: number) =>
      expect(page.locator('html')).toHaveAttribute('data-worker-request-count', String(count)),
    release: () => page.evaluate(() => document.dispatchEvent(new Event('release-worker-request'))),
    reject: () => page.evaluate(() => document.dispatchEvent(new Event('reject-worker-request')))
  };
}

/** Keep the rendered WebGL pixels readable without taking screenshots of the rest of the UI. */
async function observePrintCanvas(page: Page) {
  await page.emulateMedia({ colorScheme: 'light' });
  await page.addInitScript(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Called below with the original canvas as its receiver.
    const getContext = HTMLCanvasElement.prototype.getContext;
    Object.defineProperty(HTMLCanvasElement.prototype, 'getContext', {
      value(this: HTMLCanvasElement, type: string, settings?: WebGLContextAttributes) {
        const options = type === 'webgl2' ? { ...settings, preserveDrawingBuffer: true } : settings;
        return Reflect.apply(getContext, this, [type, options]);
      }
    });
  });
  const canvas = bench(page).getByRole('application', { name: 'Print bed' }).locator('canvas');
  const colouredPixels = (kind: 'handles' | 'islands') =>
    canvas.evaluate((node: HTMLCanvasElement, kind) => {
      const context = node.getContext('webgl2');
      if (!context) throw new Error('No WebGL preview.');
      const { width, height } = node;
      const pixels = new Uint8Array(4 * width * height);
      context.readPixels(0, 0, width, height, context.RGBA, context.UNSIGNED_BYTE, pixels);
      let count = 0;
      let x = 0;
      let y = 0;
      let leftmost: [number, number] = [Infinity, 0];
      for (let i = 0; i < pixels.length; i += 4) {
        const [r, g, b] = [pixels[i] ?? 0, pixels[i + 1] ?? 0, pixels[i + 2] ?? 0];
        // Saturated blue handles and amber island highlights stand out from the plate and bed.
        const matches =
          kind === 'handles'
            ? b >= 165 && b - r >= 75 && b - g >= 65
            : r >= 170 && r - g >= 35 && g - b >= 35;
        if (!matches) continue;
        count++;
        const [column, row] = [(i / 4) % width, height - 1 - Math.floor(i / 4 / width)];
        x += column;
        y += row;
        if (column < leftmost[0]) leftmost = [column, row];
      }
      const box = node.getBoundingClientRect();
      return {
        count,
        left: {
          x: box.left + (leftmost[0] / width) * box.width,
          y: box.top + (leftmost[1] / height) * box.height
        },
        x: box.left + (x / count / width) * box.width,
        y: box.top + (y / count / height) * box.height
      };
    }, kind);
  return {
    canvas,
    frame: async () =>
      createHash('sha256')
        .update(await canvas.evaluate((node: HTMLCanvasElement) => node.toDataURL()))
        .digest('hex'),
    handles: () => colouredPixels('handles'),
    islandPixels: async () => (await colouredPixels('islands')).count
  };
}

/** Files in a downloaded zip, counted by their entries in its central directory. */
async function zipEntries(page: Page, click: () => Promise<void>): Promise<number> {
  const download = page.waitForEvent('download');
  await click();
  const zip = await readFile(await (await download).path());
  return zip.toString('latin1').split('PK\x01\x02').length - 1;
}

test('a picture becomes a chart and files', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'What are you making?' })).toBeVisible();
  await expect(bench(page)).toHaveCSS('background-image', /linear-gradient.*linear-gradient/);
  await expect(bench(page)).not.toHaveCSS('background-color', 'rgba(0, 0, 0, 0)');
  await expect(page.getByText(/^Engine \d/)).toBeVisible();

  await openFittedPicture(page);
  const sizing = settings(page).getByRole('region', { name: 'Tile sizing' });
  const sizingHeading = sizing.getByRole('button', { name: 'Tile sizing', exact: true });
  await expect(sizingHeading).toHaveAttribute('aria-expanded', 'false');
  const sizingHelp = sizing.getByRole('button', { name: 'About tile sizing' });
  await sizingHelp.click();
  await expect(sizing.getByText(/Keeps one tile per artwork pixel/)).toBeVisible();
  await expect(sizingHeading).toHaveAttribute('aria-expanded', 'false');
  await sizingHelp.click();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('chart-0.png', { exact: true })).toBeVisible();
  // Drawn in blocks of 5 pixels, it is pixel art of 8 by 6.
  await openSection(settings(page), 'Tile sizing');
  await expect(page.getByRole('button', { name: 'Fit to bed' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByText('8 × 6 tiles · 48 in all · 5 paints')).toBeVisible();
  await expect(page.getByRole('img', { name: 'The chart, 8 by 6 tiles' })).toBeVisible();

  await exportButton(page).click();
  expect(await savedName(page, () => page.getByRole('button', { name: 'Save PDF' }).click())).toBe(
    'chart-0-chart.pdf'
  );
  await page.getByRole('button', { name: 'Tiles only' }).click();
  expect(await savedName(page, () => page.getByRole('button', { name: 'Save PNG' }).click())).toBe(
    'chart-0-tiles.png'
  );
  expect(
    await savedName(page, () => page.getByRole('button', { name: 'Save all stencils' }).click())
  ).toBe('chart-0-stencils.zip');
  expect(
    await savedName(page, () => page.getByRole('button', { name: /^Save stencil 1,/ }).click())
  ).toMatch(/^chart-0-stencil-01-[0-9a-f]{6}\.stl$/);
  await backToWorkbench(page).click();

  expect(problems).toEqual([]);
});

test('a mistake is explained and can be undone', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openFittedPicture(page);
  await openSection(settings(page), 'Tile sizing');
  await page.getByRole('button', { name: 'Resample' }).click();
  const width = page.getByLabel('Width (mm)', { exact: true });
  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });

  await width.fill('47');
  await page.getByLabel('Height (mm)', { exact: true }).fill('40');
  await expect(undo).toBeEnabled();
  await width.fill('-5');
  await expect(page.getByRole('alert')).toHaveText(
    'The canvas width must be between 1 and 10000 mm.'
  );
  await expect(exportButton(page)).toBeEnabled();

  await undo.click();
  await expect(width).toHaveValue('47');
  await expect(page.getByRole('alert')).toHaveCount(0);
  await expect(page.getByText('8 × 6 tiles · 48 in all · 5 paints')).toBeVisible();

  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' }).click();
  await expect(width).toHaveValue('-5');
  await page.keyboard.press('Control+z');
  await expect(width).toHaveValue('47');

  // The picture, its edits and view survive a reload.
  await showView(page, 'Print bed');
  await saved(page);
  await page.reload();
  await expect(page.getByLabel('Width (mm)', { exact: true })).toHaveValue('47');
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('chart-0.png', { exact: true })).toBeVisible();
  await expectView(page, 'Print bed');

  expect(problems).toEqual([]);
});

test('a selected paint keeps its place when a photo is reduced to new colours', async ({
  page
}) => {
  await page.goto('/');
  const photo = fileURLToPath(
    new URL('../../fixtures/reference/plates-photo.png', import.meta.url)
  );
  await workspaceReady(page);
  await page.getByRole('button', { name: 'Tile grid', exact: true }).click();
  await page.getByLabel('Picture file', { exact: true }).setInputFiles(photo);
  await expect(page.getByRole('img', { name: 'The chart, 34 by 23 tiles' })).toBeVisible();
  await artworkPaints(page);
  const paint = page.getByRole('button', { name: /^Paint 4,/ });
  await paint.click();
  const original = await paint.getAttribute('aria-label');

  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel('Tile (mm)', { exact: true }).fill('6');
  await expect(page.getByRole('img', { name: 'The chart, 29 by 19 tiles' })).toBeVisible();
  expect(await paint.getAttribute('aria-label')).not.toBe(original);
  await expect(paint).toHaveAttribute('aria-pressed', 'true');
});

test('the example, a dropped picture and the theme', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');

  await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('fox.png', { exact: true })).toBeVisible();
  await expect(page.getByRole('img', { name: 'The chart, 22 by 22 tiles' })).toBeVisible();

  const bytes = readFileSync(IMAGE).toString('base64');
  await page.evaluate((base64) => {
    const data = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    const transfer = new DataTransfer();
    transfer.items.add(new File([data], 'dropped.png', { type: 'image/png' }));
    window.dispatchEvent(new DragEvent('drop', { dataTransfer: transfer, cancelable: true }));
  }, bytes);
  await expect(page.getByRole('dialog', { name: 'Open “dropped”' })).toBeVisible();
  await page.getByRole('button', { name: 'Start new project', exact: true }).click();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('dropped.png', { exact: true })).toBeVisible();

  await showBedTop(page);
  await expect(page.getByRole('img', { name: /^Stencil 1 .* on a .* mm bed\./ })).toBeVisible();

  const root = page.locator('html');
  const storedTheme = () =>
    page.evaluate(
      () =>
        new Promise<string | undefined>((resolve, reject) => {
          const request = indexedDB.open('stencilator-workspace', 1);
          request.onerror = () => {
            reject(request.error ?? new Error('The workspace database could not open.'));
          };
          request.onsuccess = () => {
            const db = request.result;
            const read = db.transaction('workspace').objectStore('workspace').get('preferences');
            read.onerror = () => {
              db.close();
              reject(read.error ?? new Error('The saved preferences could not be read.'));
            };
            read.onsuccess = () => {
              db.close();
              resolve((read.result as { value: { theme: string } } | undefined)?.value.theme);
            };
          };
        })
    );
  await pickTheme(page, 'Dark');
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await saved(page);
  await expect.poll(storedTheme).toBe('dark');
  await page.evaluate(() => {
    localStorage.setItem('stencilator.theme', JSON.stringify('auto'));
  });
  await page.reload();
  await expect(projectTitle(page, 'dropped')).toBeVisible();
  await expect(root).toHaveAttribute('data-theme', 'dark');
  await pickTheme(page, 'System');
  await expect(root).toHaveAttribute('data-theme', 'auto');
  await expect.poll(storedTheme).toBe('auto');
  await page.evaluate(() => {
    localStorage.setItem('stencilator.theme', JSON.stringify('dark'));
  });
  await page.reload();
  await expect(projectTitle(page, 'dropped')).toBeVisible();
  await expect(root).toHaveAttribute('data-theme', 'auto');

  expect(problems).toEqual([]);
});

test('a pixel-art SVG gets a tile per square, and other drawings say why not', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  const start = async (file: string) => {
    await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
    const chooser = page.waitForEvent('filechooser');
    await page.getByRole('button', { name: 'Choose artwork…' }).click();
    await (await chooser).setFiles(file);
  };

  await start(FOX_SVG);
  const chart = page.getByRole('img', { name: 'The chart, 22 by 22 tiles' });
  await expect(chart).toBeVisible();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('fox.svg', { exact: true })).toBeVisible();
  await expect(page.getByText('22 × 22 px', { exact: true }).first()).toBeVisible();
  await saved(page);
  await page.reload();
  await expect(chart).toBeVisible();

  await startNew(page);
  await start(BADGE_SVG);
  await expect(
    page.getByText(
      'This drawing is not pixel art: it has curves or slanted edges. Tiles need filled squares on one grid. It opened in Free-form instead.'
    )
  ).toBeVisible();
  await openSection(settings(page), 'Stencil mode');
  const modes = page.getByRole('group', { name: 'Stencil mode' });
  await expect(modes.getByRole('button', { name: 'Tiles', exact: true })).toBeDisabled();
  expect(problems).toEqual([]);
});

test('a second drop during a project open tells the user to retry', async ({ page }) => {
  await page.goto('/');
  await workspaceReady(page);
  await page.evaluate((base64) => {
    const bytes = Uint8Array.from(atob(base64), (c) => c.charCodeAt(0));
    for (const name of ['first.png', 'second.png']) {
      const transfer = new DataTransfer();
      transfer.items.add(new File([bytes], name, { type: 'image/png' }));
      window.dispatchEvent(new DragEvent('drop', { dataTransfer: transfer, cancelable: true }));
    }
  }, readFileSync(IMAGE).toString('base64'));
  await expect(page.getByRole('alert')).toContainText(OPEN_BUSY);
  await expect(projectTitle(page, 'first')).toBeVisible();
  await expect(page.getByRole('dialog')).toHaveCount(0);
});

test('the open shortcut stays in the app during a project transition', async ({ page }) => {
  const request = await controlWorkerRequest(page, 'open');
  await page.goto('/');
  await workspaceReady(page);
  await request.hold();
  await openFittedPicture(page);
  await request.held();

  const prevented = await page.evaluate(() =>
    ['ctrlKey', 'metaKey'].map(
      (modifier) =>
        !window.dispatchEvent(
          new KeyboardEvent('keydown', { key: 'o', [modifier]: true, cancelable: true })
        )
    )
  );
  expect.soft(prevented).toEqual([true, true]);
  await expect(page.getByRole('alert')).toHaveText(OPEN_BUSY);
  await request.release();
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
});

test('the Projects dialog routes both open shortcuts to the project picker', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  for (const modifier of ['Control', 'Meta']) {
    const dialog = await projects(page, 'chart-0');
    await dialog.getByRole('searchbox').focus();
    const chooser = page.waitForEvent('filechooser');
    await page.keyboard.press(`${modifier}+o`);
    const picker = await chooser;
    expect(await picker.element().getAttribute('aria-label')).toBe('Stencilator project file');
    await picker.setFiles([]);
    await expect(dialog).not.toBeVisible();
  }
  const trigger = projectButton(page);
  await trigger.press('Enter');
  await expect(page.getByRole('dialog', { name: 'Projects', exact: true })).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(trigger).toBeFocused();
});

test('a theme write failure keeps the local choice through a workspace refresh', async ({
  page
}) => {
  await page.goto('/');
  await workspaceReady(page);
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored after the failed write.
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') {
        IDBDatabase.prototype.transaction = transaction;
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });
  const root = page.locator('html');
  await pickTheme(page, 'Dark');
  await expect(page.getByRole('alert')).toHaveText('The browser ran out of storage space.');
  await expect(root).toHaveAttribute('data-theme', 'dark');

  await projects(page);
  await page.keyboard.press('Escape');
  await managePrinters(page);
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await profiles.getByRole('textbox', { name: 'Profile name' }).fill('Sheet A');
  await profiles.getByRole('button', { name: 'Save profile' }).click();
  // The option comes from the refreshed IndexedDB snapshot.
  await expect(profiles.getByRole('option', { name: 'Sheet A' })).toBeAttached();
  await expect(root).toHaveAttribute('data-theme', 'dark');
  expect(await page.evaluate(() => localStorage.getItem('stencilator.theme'))).toBe('"dark"');

  await page.reload();
  await workspaceReady(page);
  await expect(root).toHaveAttribute('data-theme', 'auto');
});

test('pixel art, with paints merged and the canvas colour left without a stencil', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await expect(page.getByText('22 × 22 tiles · 484 in all · 4 paints')).toBeVisible();

  // White is the canvas colour, so it starts without a stencil.
  // Found by colour: merging renumbers the paints after the one merged away.
  await artworkPaints(page);
  const white = page.getByRole('checkbox', { name: /^Stencil for paint \d+, #FFFFFF$/ });
  await expect(white).not.toBeChecked();
  await expect(page.getByRole('checkbox', { name: 'Stencil for paint 1, #2B2320' })).toBeChecked();

  await page.getByRole('button', { name: /^Paint 2, #9C3D17,/ }).click();
  await page.getByRole('button', { name: 'Merge paint 2, #9C3D17, into paint 3, #E8772E' }).click();
  await expect(page.getByText('22 × 22 tiles · 484 in all · 3 paints')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Paint 2, #E8772E,/ })).toHaveAttribute(
    'aria-pressed',
    'true'
  );

  await exportButton(page).click();
  await expect(page.getByText('All 2 stencils')).toBeVisible();
  await expect(page.getByRole('button', { name: /^Save stencil 3,/ })).toHaveCount(0);
  expect(
    await zipEntries(page, () => page.getByRole('button', { name: 'Save all stencils' }).click())
  ).toBe(2);
  await backToWorkbench(page).click();

  await white.check();
  await exportButton(page).click();
  await expect(page.getByText('All 3 stencils')).toBeVisible();
  await backToWorkbench(page).click();

  await page.getByRole('button', { name: 'Undo merging #9C3D17 into #E8772E' }).click();
  await expect(page.getByText('22 × 22 tiles · 484 in all · 4 paints')).toBeVisible();

  expect(problems).toEqual([]);
});

test('an SVG becomes checked plates and reopens with its project settings', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();

  const status = bench(page).getByRole('status');
  await expect(status).toHaveText('70 × 70 mm · 3 paints · 2 plates · 0.1 mm cells');
  await openSection(settings(page), 'Stencil mode');
  await expect(page.getByRole('button', { name: 'Tiles', exact: true })).toBeDisabled();
  await showBedTop(page);
  await expect(bench(page).locator('svg.plate')).toBeVisible();
  const islands = bench(page).getByRole('checkbox', { name: /^Islands\b/ });
  await islands.uncheck();
  await expect(islands).not.toBeChecked();
  await changeBed(page, '80', '256');
  await artworkPaints(page);
  await expect(bench(page).getByText('Too large for this bed', { exact: true })).toBeVisible();

  await exportButton(page).click();
  const printProject = page.getByRole('button', { name: 'Save 3MF' });
  expect(await savedName(page, () => printProject.click())).toBe('badge-plates.3mf');
  expect(
    await zipEntries(page, () => page.getByRole('button', { name: 'Save STL zip' }).click())
  ).toBe(2);
  expect(
    await savedName(page, () => page.getByRole('button', { name: 'Save plate 2, #EF7D2D' }).click())
  ).toBe('badge-plate-02-ef7d2d.stl');

  const file = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download project', exact: true }).click();
  const design = await file;
  expect(design.suggestedFilename()).toBe('Paint Club badge.stencilator');
  const buffer = await readFile(await design.path());
  await startNew(page);
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Import a project…' }).click();
  await (
    await chooser
  ).setFiles({ name: design.suggestedFilename(), mimeType: 'application/json', buffer });
  await expect(status).toHaveText('70 × 70 mm · 3 paints · 2 plates · 0.1 mm cells');
  await expectPrinter(page, '80 × 256 mm');
  expect(problems).toEqual([]);
});

test('typed text uses the selected font and can be saved with every paint unticked', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('AO8');
  await artworkPaints(page);
  await expect(page.getByText('4 loose islands', { exact: true })).toBeVisible();

  await page.getByRole('button', { name: /^Paint 2, #FFFFFF,/ }).click();
  await page.getByRole('button', { name: 'Switch to Allerta Stencil' }).click();
  await expect(page.getByRole('combobox', { name: 'Font' })).toHaveValue(
    'AllertaStencil-Regular.ttf'
  );
  await artworkPaints(page);
  await page.getByRole('button', { name: /^Paint 1, #000000,/ }).click();
  await expect(page.getByText('4 loose islands', { exact: true })).toHaveCount(0);
  await showView(page, 'Side by side');
  await expect(
    page.getByRole('img', { name: 'The artwork at its original colours' })
  ).toBeVisible();

  await page.getByRole('checkbox', { name: 'Stencil for paint 1, #000000' }).uncheck();
  await expect(bench(page).getByRole('status')).toHaveText(/2 paints · 0 plates/);
  await expect(page.getByRole('alert')).toHaveCount(0);
  await exportButton(page).click();
  await expect(page.getByRole('button', { name: 'Save 3MF' })).toHaveCount(0);
  expect(
    await savedName(page, () =>
      page.getByRole('button', { name: 'Download project', exact: true }).click()
    )
  ).toBe('Text stencil.stencilator');
  expect(problems).toEqual([]);
});

test('a piece that only thin necks hold is counted and marked on the plate', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await workspaceReady(page);
  // A 15 mm square with a slit round it, left standing on a 0.4 mm neck in each side.
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="40mm" height="40mm" viewBox="0 0 40 40">
    <path fill="#141414" fill-rule="evenodd" d="M12 12H28V28H12ZM12.5 12.5H27.5V27.5H12.5Z"/>
    <path fill="#fff" d="M19.8 11H20.2V29H19.8ZM11 19.8H29V20.2H11Z"/></svg>`;
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'thin-necks.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(svg)
  });
  await artworkPaints(page);
  await expect(page.getByText('1 weakly held piece', { exact: true })).toBeVisible();
  await showBedTop(page);
  const marked = bench(page).locator('svg.plate path.weak');
  await expect(marked).toHaveCount(1);
  await bench(page)
    .getByRole('checkbox', { name: /^Weakly held\b/ })
    .uncheck();
  await expect(marked).toHaveCount(0);
  expect(problems).toEqual([]);
});

test('flat bridges hold a text island and stay with the saved project', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await artworkPaints(page);
  const loose = page.getByText('1 loose island', { exact: true });
  await expect(loose).toBeVisible();

  await openSection(settings(page), 'Bridges');
  const modes = page.getByRole('group', { name: 'Bridges' });
  const bridges = modes.getByRole('button', { name: 'Flat', exact: true });
  const added = page.getByText(/^2 flat bridges ·/);
  const width = page.getByRole('region', { name: 'Bridges' }).getByLabel('Width (mm)');
  await bridges.click();
  await expect(added).toBeVisible();
  await expect(loose).toHaveCount(0);
  await width.fill('1.4');

  const design = await downloadProject(page);
  const buffer = await readFile(await design.path());
  expect(buffer.toString('utf8')).toContain('"bridge_width_mm": 1.4');
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: 'Restored flat bridges.stencilator',
    mimeType: 'application/json',
    buffer
  });
  await expect(projectTitle(page, 'Restored flat bridges')).toBeVisible();
  await saved(page);
  await expect(bridges).toHaveAttribute('aria-pressed', 'true');
  await expect(width).toHaveValue('1.4');
  await expect(added).toBeVisible();
  await modes.getByRole('button', { name: 'None', exact: true }).click();
  await expect(loose).toBeVisible();
  expect(problems).toEqual([]);
});

test('a fill plate covers the flat bridges, exports with its plate and stays with the project', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await artworkPaints(page);
  await openSection(settings(page), 'Bridges');
  const region = page.getByRole('region', { name: 'Bridges' });
  await page
    .getByRole('group', { name: 'Bridges' })
    .getByRole('button', { name: 'Flat', exact: true })
    .click();
  await expect(page.getByText(/^2 flat bridges ·/)).toBeVisible();
  const fill = region.getByRole('checkbox', { name: 'Add a fill plate for the gaps' });
  const overlap = region.getByLabel('Fill overlap (mm)');
  await expect(overlap).toHaveCount(0);
  await fill.check();
  await expect(overlap).toHaveValue('1');
  await expect(page.getByText(/^2 flat bridges · [\d.]+ mm² for the fill plate$/)).toBeVisible();
  await overlap.fill('1.5');

  await exportButton(page).click();
  expect(
    await zipEntries(page, () => page.getByRole('button', { name: 'Save STL zip' }).click())
  ).toBe(2);
  expect(
    await savedName(page, () =>
      page.getByRole('button', { name: /^Save the fill plate for plate 1, #/ }).click()
    )
  ).toMatch(/plate-01-[0-9a-f]{6}-fill\.stl$/);
  await backToWorkbench(page).click();

  const design = await downloadProject(page);
  const project = JSON.parse((await readFile(await design.path())).toString('utf8')) as {
    stencilator: number;
    freeform: { fill_overlap_mm?: number };
  };
  expect(project.stencilator).toBe(11);
  expect(project.freeform.fill_overlap_mm).toBe(1.5);
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: 'Restored fill plates.stencilator',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(project))
  });
  await expect(projectTitle(page, 'Restored fill plates')).toBeVisible();
  await openSection(settings(page), 'Bridges');
  await expect(fill).toBeChecked();
  await expect(overlap).toHaveValue('1.5');
  await fill.uncheck();
  await expect(page.getByText(/^2 flat bridges · [\d.]+ mm² masked$/)).toBeVisible();
  expect(problems).toEqual([]);
});

test('an imported keyed project keeps its frame in the print files and when saved', async ({
  page
}) => {
  const problems = watchForProblems(page);
  const badge = new URL('../../fixtures/svg/badge.svg', import.meta.url);
  const project = {
    stencilator: 3,
    source: { kind: 'svg', name: 'badge.svg', data: readFileSync(badge).toString('base64') },
    freeform: { registration_clearance_mm: 0.35 },
    stencils: { bed_mm: [95, 96] }
  };
  await page.goto('/');
  await workspaceReady(page);
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: 'keyed.stencilator',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(project))
  });
  const files = exportButton(page);
  await files.click();
  await expect(
    page.getByRole('region', { name: 'Print-bed fit' }).getByText(/Registration frame.*Too large/)
  ).toBeVisible();
  const included = page.getByText(/Both print files include the registration frame/);
  await expect(included).toBeVisible();
  const zip = page.getByRole('button', { name: 'Save STL zip' });
  expect(await zipEntries(page, () => zip.click())).toBe(3);

  const file = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download project', exact: true }).click();
  const buffer = await readFile(await (await file).path());
  expect(JSON.parse(buffer.toString('utf8'))).toMatchObject({
    freeform: { registration_clearance_mm: 0.35 },
    stencils: { bed_mm: [95, 96] }
  });

  await page.getByLabel('Picture file', { exact: true }).setInputFiles(fileURLToPath(badge));
  await page.getByRole('button', { name: 'Start new project', exact: true }).click();
  await files.click();
  await expect(included).toHaveCount(0);
  expect(await zipEntries(page, () => zip.click())).toBe(2);
  expect(problems).toEqual([]);
});

test('raised support edits validate both ends, persist and undo', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await openSection(settings(page), 'Bridges');
  await artworkPaints(page);
  const supports = page.getByRole('region', { name: 'Bridges' });
  await supports.getByRole('button', { name: 'Raised', exact: true }).click();
  const two = artwork(page).getByText('2 raised bridges', { exact: true });
  await expect(two).toBeVisible();
  const first = supports.getByRole('button', { name: /^1 · Raised bridge/ });
  await showBedTop(page);
  await first.click();
  await moveSelectedBridge(page);
  await expectView(page, 'Top');
  const endX = bench(page).getByLabel('End 1 X (mm)');
  const moved = String(Math.round(Number(await endX.inputValue()) * 1000 + 20) / 1000);
  await endX.fill('-1');
  const apply = bench(page).getByRole('button', { name: 'Apply', exact: true });
  await apply.click();
  await expect(bench(page).getByRole('alert')).toHaveText(
    'Each end needs room for its full landing on solid material.'
  );
  await endX.fill(moved);
  await apply.click();
  await expect(apply).toHaveCount(0);
  await expect(first).toBeEnabled();

  const design = await downloadProject(page);
  const buffer = await readFile(await design.path());
  expect(buffer.toString('utf8')).toContain('"stencilator": 13');
  expect(buffer.toString('utf8')).toContain('"support_edits": [');
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: 'Restored raised endpoints.stencilator',
    mimeType: 'application/json',
    buffer
  });
  await expect(projectTitle(page, 'Restored raised endpoints')).toBeVisible();
  await saved(page);
  await expect(first).toBeEnabled();
  await first.click();
  await moveSelectedBridge(page);
  await expect(endX).toHaveValue(moved);
  await page.keyboard.press('Escape');
  await expect(apply).toHaveCount(0);
  await first.click();
  await bridgeDialog(page).getByRole('button', { name: 'Remove bridge' }).click();
  await expect(bench(page).getByText('1 raised bridge', { exact: true })).toBeVisible();
  await expect(bench(page).getByText('1 island with one bridge towards the rim')).toBeVisible();
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(two).toBeVisible();
  await supports.getByRole('button', { name: 'Restore suggestions' }).click();
  await expect(supports.getByRole('button', { name: 'Restore suggestions' })).toHaveCount(0);
  await expect(two).toBeVisible();

  await first.click();
  await bridgeDialog(page).getByRole('button', { name: 'Remove bridge' }).click();
  await expect(bench(page).getByText('1 raised bridge', { exact: true })).toBeVisible();
  await settings(page).getByText('Plate & registration', { exact: true }).click();
  await page.getByLabel('Margin (mm)', { exact: true }).fill('9');
  await expect(
    bench(page).getByText('1 saved removal no longer matches the suggestions')
  ).toBeVisible();
  await supports.getByRole('button', { name: /Old removal/ }).click();
  await bridgeDialog(page).getByRole('button', { name: 'Discard old removal' }).click();
  await expect(supports.getByRole('button', { name: /Old removal/ })).toHaveCount(0);
  await expect(two).toBeVisible();
  expect(problems).toEqual([]);
});

const bridgeDialog = (page: Page) =>
  page.getByRole('dialog', { name: /^\d+ · (Raised bridge|Flat bridge)$/ });

async function moveSelectedBridge(page: Page): Promise<void> {
  await bridgeDialog(page).getByRole('button', { name: 'Move ends', exact: true }).click();
  await bench(page).getByText('Enter end coordinates', { exact: true }).click();
}

test('the canvas shows the bridge feet and applies dimensions to one or all bridges', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await openSection(settings(page), 'Bridges');
  await settings(page).getByRole('button', { name: 'Raised', exact: true }).click();
  await showBedTop(page);

  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  const second = bench(page).getByRole('button', { name: '2 · Raised bridge', exact: true });
  const numberSize = () =>
    first.locator('text').evaluate((label: SVGTextElement) => {
      const matrix = label.getScreenCTM();
      return matrix
        ? Math.hypot(matrix.a, matrix.b) * parseFloat(getComputedStyle(label).fontSize)
        : 0;
    });
  expect(await numberSize()).toBeCloseTo(11, 1);
  await bench(page).getByRole('button', { name: 'Fit part', exact: true }).click();
  await bench(page).getByRole('application', { name: 'Print bed' }).press('+');
  await expect.poll(numberSize).toBeCloseTo(11, 1);
  await bench(page).getByRole('button', { name: 'Reset view' }).click();
  const feet = first.locator('path.feet');
  await expect(feet).toHaveAttribute('d', /M.*M/);
  const before = await feet.getAttribute('d');
  const popover = bridgeDialog(page);
  await first.click();
  await popover.getByLabel('Width (mm)').fill('0.9');
  await expect(first.locator('path.guide')).toBeVisible();
  await popover.getByLabel('Roof profile').selectOption('flat');
  await popover.getByRole('button', { name: 'Apply to this bridge', exact: true }).click();
  await expect(popover).toHaveCount(0);
  await expect(feet).not.toHaveAttribute('d', before ?? '');

  await expect(second).toBeEnabled();
  await second.press('Enter');
  await expect(popover.getByLabel('Width (mm)')).toHaveValue('1.6');
  await expect(popover.getByLabel('Roof profile')).toHaveValue('triangular');
  await page.keyboard.press('Escape');
  const file = await downloadProject(page);
  const buffer = await readFile(await file.path());
  expect(buffer.toString()).toContain('"stencilator": 13');
  expect(buffer.toString()).toContain('"fit_to_room": true');
  expect(buffer.toString()).toContain('"roof": "triangular"');
  expect(buffer.toString()).toContain('"roof": "flat"');
  expect(buffer.toString()).toContain('"normal_roof": true');
  expect(buffer.toString()).toContain('"chamfer_feet": true');
  expect(buffer.toString()).toContain('"smooth_joins": true');
  await saved(page);
  await page.reload();
  await expect(first).toBeEnabled();
  await first.press('Enter');
  await expect(popover.getByLabel('Width (mm)')).toHaveValue('0.9');
  await expect(popover.getByLabel('Roof profile')).toHaveValue('flat');
  await popover.getByLabel('Roof profile').selectOption('teardrop');
  await popover.getByRole('button', { name: 'Apply to all raised bridges', exact: true }).click();
  await expect(popover).toHaveCount(0);
  await expect(second).toBeEnabled();
  await second.press('Enter');
  await expect(popover.getByLabel('Width (mm)')).toHaveValue('0.9');
  await expect(popover.getByLabel('Roof profile')).toHaveValue('teardrop');
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Undo (Ctrl+Z)', exact: true }).click();
  await expect(first).toBeEnabled();
  await first.press('Enter');
  await expect(popover.getByLabel('Roof profile')).toHaveValue('flat');
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)', exact: true }).click();

  await exportButton(page).click();
  const packed = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Save 3MF', exact: true }).click();
  expect((await packed).suggestedFilename()).toMatch(/\.3mf$/);
  expect(problems).toEqual([]);
});

async function openRaisedText(page: Page): Promise<void> {
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await openSection(settings(page), 'Bridges');
  await settings(page).getByRole('button', { name: 'Raised', exact: true }).click();
}

test('a format-6 raised bridge keeps its old mesh until smooth joins are enabled', async ({
  page
}) => {
  const problems = watchForProblems(page);
  const legacy = {
    stencilator: 6,
    mode: 'freeform',
    source: { kind: 'text', text: 'O', font_mm: 30, colour: '#1d2f5c' },
    freeform: {
      raised_connectors: { width_mm: 1.2, roof: 'teardrop', normal_roof: true, chamfer_feet: true }
    }
  };
  const open = async (name: string, buffer: Buffer) => {
    await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
      name: `${name}.stencilator`,
      mimeType: 'application/json',
      buffer
    });
    await expect(projectTitle(page, name)).toBeVisible();
    await saved(page);
  };
  const print = async () => {
    await exportButton(page).click();
    const file = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Save 3MF', exact: true }).click();
    const bytes = await readFile(await (await file).path());
    await backToWorkbench(page).click();
    return bytes;
  };

  await page.goto('/');
  await workspaceReady(page);
  await open('Legacy joins', Buffer.from(JSON.stringify(legacy)));
  const before = await print();
  const copy = await readFile(await (await downloadProject(page)).path());
  expect(JSON.parse(copy.toString())).toMatchObject(legacy);
  expect(copy.toString()).not.toContain('smooth_joins');
  await open('Legacy copy', copy);
  expect(await print()).toEqual(before);

  await openSection(settings(page), 'Bridges');
  await settings(page).getByText('Raised bridge defaults', { exact: true }).click();
  const smooth = settings(page).getByRole('checkbox', {
    name: 'Smooth foot bevels and roof joins'
  });
  await expect(smooth).not.toBeChecked();
  await smooth.check();
  const upgraded = await readFile(await (await downloadProject(page)).path());
  expect(JSON.parse(upgraded.toString())).toMatchObject({
    stencilator: 7,
    freeform: { raised_connectors: { ...legacy.freeform.raised_connectors, smooth_joins: true } }
  });
  const changed = await print();
  expect(changed).not.toEqual(before);
  await open('Smooth copy', upgraded);
  expect(await print()).toEqual(changed);
  expect(problems).toEqual([]);
});

test('an older project keeps its bridge placement until spreading is ticked', async ({ page }) => {
  const problems = watchForProblems(page);
  const legacy = {
    stencilator: 9,
    mode: 'freeform',
    source: { kind: 'text', text: 'O', font_mm: 30, colour: '#1d2f5c' },
    freeform: { raised_connectors: { width_mm: 1.2, clearance_mm: 4 } }
  };
  const open = async (name: string, buffer: Buffer) => {
    await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
      name: `${name}.stencilator`,
      mimeType: 'application/json',
      buffer
    });
    await expect(projectTitle(page, name)).toBeVisible();
    await saved(page);
  };
  const print = async () => {
    await exportButton(page).click();
    const file = page.waitForEvent('download');
    await page.getByRole('button', { name: 'Save 3MF', exact: true }).click();
    const bytes = await readFile(await (await file).path());
    await backToWorkbench(page).click();
    return bytes;
  };

  await page.goto('/');
  await workspaceReady(page);
  await open('Legacy placement', Buffer.from(JSON.stringify(legacy)));
  const before = await print();
  await openSection(settings(page), 'Bridges');
  const spread = settings(page).getByRole('checkbox', { name: 'Spread bridges round each island' });
  const note = settings(page).getByText('This project keeps the placement of earlier versions.', {
    exact: false
  });
  await expect(spread).not.toBeChecked();
  await expect(note).toBeVisible();
  // Unchanged, it downloads as it came, and still opens placed as it was.
  const copy = await readFile(await (await downloadProject(page)).path());
  expect(JSON.parse(copy.toString())).toMatchObject(legacy);
  expect(copy.toString()).not.toContain('spread_supports');
  await open('Legacy copy', copy);
  expect(await print()).toEqual(before);
  await openSection(settings(page), 'Bridges');

  await spread.check();
  await expect(note).toBeHidden();
  const upgraded = await readFile(await (await downloadProject(page)).path());
  const project = JSON.parse(upgraded.toString()) as { stencilator: number; freeform: object };
  expect(project.stencilator).toBe(10);
  expect(project.freeform).not.toHaveProperty('spread_supports');
  const changed = await print();
  expect(changed).not.toEqual(before);
  await open('Spread copy', upgraded);
  expect(await print()).toEqual(changed);
  expect(problems).toEqual([]);
});

/** Starts a text project with raised supports and shows its plate. */
async function showRaisedPlate(page: Page): Promise<void> {
  await openRaisedText(page);
  await showBedTop(page);
}

test('placing a bridge hands focus back when it ends', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  const add = addPrint(page);
  const cancel = bench(page).getByRole('button', { name: 'Cancel', exact: true });
  await add.press('Enter');
  await page.keyboard.press('Tab');
  await expect(addBridge(page)).toBeFocused();
  await page.keyboard.press('Enter');
  await cancel.press('Enter');
  await expect(add).toBeFocused();
  await add.press('Space');
  await addBridge(page).press('Enter');
  await expect(cancel).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(add).toBeFocused();

  // A control that stays in view gets focus back itself.
  const supports = page.getByRole('region', { name: 'Bridges' });
  const listed = supports.getByRole('button', { name: 'Add bridge', exact: true });
  await listed.press('Enter');
  await cancel.press('Enter');
  await expect(listed).toBeFocused();

  // Moving the ends closes the bridge editor, so focus goes to the plate's Add support.
  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  await expect(first).toBeEnabled();
  await first.press('Enter');
  await bridgeDialog(page).getByRole('button', { name: 'Move ends', exact: true }).press('Enter');
  await expect(cancel).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(add).toBeFocused();

  // After Apply, Add support is disabled while the plate rebuilds; focus waits for it.
  await expect(first).toBeEnabled();
  await first.press('Enter');
  await moveSelectedBridge(page);
  const endX = bench(page).getByLabel('End 1 X (mm)');
  await endX.fill(String(Math.round(Number(await endX.inputValue()) * 1000 + 20) / 1000));
  await bench(page).getByRole('button', { name: 'Apply', exact: true }).press('Enter');
  await expect(cancel).toHaveCount(0);
  await expect(add).toBeFocused();
  expect(problems).toEqual([]);
});

test('raised bridges fit their room until told to keep one size', async ({ page }) => {
  await page.goto('/');
  await showRaisedPlate(page);
  const supports = settings(page).getByRole('region', { name: 'Bridges', exact: true });
  await supports.getByText('Raised bridge defaults', { exact: true }).click();
  await expect(supports.getByLabel('Width, up to (mm)')).toHaveValue('1.6');
  const feet = bench(page)
    .getByRole('button', { name: '1 · Raised bridge', exact: true })
    .locator('path.feet');
  const fitted = (await feet.getAttribute('d')) ?? '';
  const fit = supports.getByLabel('Fit each bridge to its room');
  await expect(fit).toBeChecked();
  await fit.uncheck();
  await expect(supports.getByLabel('Width (mm)', { exact: true })).toHaveValue('1.6');
  await expect(supports.getByText(/^Every bridge has the same width/)).toBeVisible();
  await expect(feet).not.toHaveAttribute('d', fitted);
  const file = await downloadProject(page);
  expect((await readFile(await file.path())).toString()).not.toContain('fit_to_room');
  await fit.check();
  await expect(feet).toHaveAttribute('d', fitted);
});

test('a resize that fails after its editor is closed is reported on the plate', async ({
  page
}) => {
  const check = await controlWorkerRequest(page, 'supportIssue');
  await page.goto('/');
  await showRaisedPlate(page);
  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  const popover = bridgeDialog(page);
  const alert = bench(page).getByRole('alert');
  await first.click();
  await popover.getByLabel('Width (mm)').fill('5');
  await check.hold();
  await popover.getByRole('button', { name: 'Apply to this bridge', exact: true }).click();
  await check.held();
  await popover.getByRole('button', { name: 'Close', exact: true }).click();
  await expect(popover).toHaveCount(0);
  await expect(bench(page).getByRole('status')).toHaveText('Checking landings…');
  await check.release();
  await expect(alert).toHaveText(
    'Raised bridge 1 was not changed. Each end needs room for its full landing on solid material.'
  );
  // The bridge kept its dimensions, and opening it again starts afresh.
  await first.click();
  await expect(popover.getByLabel('Width (mm)')).toHaveValue('1.6');
  await expect(alert).toHaveCount(0);
});

/** Starts a text project and moves one raised support's end, ready for Apply. */
async function moveRaisedSupport(page: Page) {
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await openSection(settings(page), 'Bridges');
  await artworkPaints(page);
  const supports = page.getByRole('region', { name: 'Bridges' });
  await supports.getByRole('button', { name: 'Raised', exact: true }).click();
  await expect(page.getByText('2 raised bridges', { exact: true })).toBeVisible();
  const first = supports.getByRole('button', { name: /^1 · Raised bridge/ });
  await first.click();
  await moveSelectedBridge(page);
  const endX = bench(page).getByLabel('End 1 X (mm)');
  const moved = String(Math.round(Number(await endX.inputValue()) * 1000 + 20) / 1000);
  await endX.fill(moved);
  await saved(page);
  return {
    apply: () => bench(page).getByRole('button', { name: 'Apply', exact: true }).click(),
    /** Checks that the open project has the moved support. */
    expectMoved: async () => {
      await openSection(settings(page), 'Bridges');
      await expect(page.getByText('Restore suggestions', { exact: true })).toBeVisible();
      await first.click();
      await moveSelectedBridge(page);
      await expect(endX).toHaveValue(moved);
      await page.keyboard.press('Escape');
    }
  };
}

test('duplicating a project waits for a running support check and saves it in both', async ({
  page
}) => {
  const check = await controlWorkerRequest(page, 'supportIssue');
  await page.goto('/');
  const support = await moveRaisedSupport(page);
  await check.hold();
  await support.apply();
  await check.held();
  await openProjectActions(page);
  await page.getByRole('button', { name: 'Duplicate', exact: true }).click();
  await check.release();
  await expect(projectTitle(page, 'Text stencil (copy)')).toBeVisible();
  await saved(page);

  // Reopen both projects from their saved records rather than this tab's Undo cache.
  await page.reload();
  await expect(projectTitle(page, 'Text stencil (copy)')).toBeVisible();
  await support.expectMoved();
  await (
    await projects(page, 'Text stencil (copy)')
  )
    .getByRole('button', { name: /^Text stencil(?! \(copy\))/ })
    .click();
  await expect(projectTitle(page, 'Text stencil')).toBeVisible();
  await support.expectMoved();
});

test('opening another project waits for a running support check and saves it', async ({ page }) => {
  const check = await controlWorkerRequest(page, 'supportIssue');
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await startNew(page);
  const support = await moveRaisedSupport(page);
  await check.hold();
  await support.apply();
  await check.held();
  const picker = await projects(page, 'Text stencil');
  await picker.getByRole('button', { name: /^chart-0/ }).click();
  await check.release();
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
  await expect(picker).toBeHidden();

  await page.reload();
  await (await projects(page, 'chart-0')).getByRole('button', { name: /^Text stencil/ }).click();
  await expect(projectTitle(page, 'Text stencil')).toBeVisible();
  await support.expectMoved();
});

test('dragging an end of the selected bridge on the plate moves it at once and can be undone', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  await artworkPaints(page);
  const two = bench(page).getByText('2 raised bridges', { exact: true });
  await expect(two).toBeVisible();
  const restore = settings(page).getByRole('button', { name: 'Restore suggestions' });
  await expect(restore).toHaveCount(0);

  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  await expect(first).toBeEnabled();
  await first.click();
  const popover = bridgeDialog(page);
  await expect(popover).toBeVisible();
  const handles = bench(page).locator('g.handle');
  await expect(handles).toHaveCount(2);
  const [start, other] = await Promise.all([
    handles.first().boundingBox(),
    handles.last().boundingBox()
  ]);
  if (!start || !other) throw new Error('The bridge handles have no box.');
  const from = { x: start.x + start.width / 2, y: start.y + start.height / 2 };
  const along = {
    x: from.x - (other.x + other.width / 2),
    y: from.y - (other.y + other.height / 2)
  };
  const length = Math.hypot(along.x, along.y);
  // A few pixels further out along the bridge, so the foot stays on solid material.
  const to = { x: from.x + (along.x / length) * 5, y: from.y + (along.y / length) * 5 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  for (let step = 1; step <= 5; step++) {
    await page.mouse.move(
      from.x + ((to.x - from.x) * step) / 5,
      from.y + ((to.y - from.y) * step) / 5
    );
  }
  await page.mouse.up();

  // There is no Apply step: the move is checked and kept, and the same bridge stays selected.
  await expect(restore).toBeVisible();
  await expect(bench(page).getByRole('alert')).toHaveCount(0);
  await expect(bench(page).getByRole('button', { name: 'Apply', exact: true })).toHaveCount(0);
  await expect(popover).toBeVisible();
  await expect(popover.getByRole('heading', { name: '1 · Raised bridge' })).toBeVisible();
  await expect(handles).toHaveCount(2);
  await expect(two).toBeVisible();

  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(restore).toHaveCount(0);
  await expect(two).toBeVisible();
  expect(problems).toEqual([]);
});

for (const angle of ['Top', '3D']) {
  test(`${angle} offers a hovered bridge's ends to drag without opening its editor`, async ({
    page
  }) => {
    const problems = watchForProblems(page);
    const preview = await observePrintCanvas(page);
    await page.goto('/');
    await showRaisedPlate(page);
    await showView(page, angle);
    await bench(page).getByRole('button', { name: 'Fit part', exact: true }).click();
    const restore = settings(page).getByRole('button', { name: 'Restore suggestions' });
    const listed = settings(page)
      .getByRole('region', { name: 'Bridges' })
      .getByRole('button', { name: /^1 · Raised bridge/ });
    const popover = bridgeDialog(page);
    const hint = page.getByText('Drag an end to move it, or click to edit', { exact: true });
    const knobs = bench(page).locator('svg.plate .handle .knob');
    const box = async (index: number) => {
      const found = await knobs.nth(index).boundingBox();
      if (!found) throw new Error('The end is not visible.');
      return { x: found.x + found.width / 2, y: found.y + found.height / 2 };
    };

    // Open the bridge once to learn where its ends are, then close it again.
    await listed.click();
    await expect(popover).toBeVisible();
    let end: { x: number; y: number };
    let middle: { x: number; y: number };
    if (angle === '3D') {
      await expect.poll(async () => (await preview.handles()).count).toBeGreaterThan(0);
      const seen = await preview.handles();
      [end, middle] = [{ x: seen.left.x + 2, y: seen.left.y }, seen];
    } else {
      const [a, b] = [await box(0), await box(1)];
      [end, middle] = [a.x < b.x ? a : b, { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }];
    }
    await page.keyboard.press('Escape');
    await expect(popover).toHaveCount(0);
    await expect(hint).toHaveCount(0);

    await page.mouse.move(middle.x, middle.y);
    await expect(hint).toBeVisible();
    if (angle === 'Top') await expect(knobs).toHaveCount(2);
    await page.mouse.move(end.x, end.y);
    await expect(hint).toBeVisible();

    // A click there, even an unsteady one, opens the editor and moves nothing.
    await page.mouse.down();
    await page.mouse.move(end.x - 2, end.y + 1);
    await page.mouse.up();
    await expect(popover).toBeVisible();
    await expect(hint).toHaveCount(0);
    await expect(restore).toHaveCount(0);
    await page.keyboard.press('Escape');
    await expect(popover).toHaveCount(0);

    // Dragging it moves the bridge, further onto solid plate, and opens nothing.
    await page.mouse.move(middle.x, middle.y);
    await expect(hint).toBeVisible();
    await page.mouse.move(end.x, end.y);
    await page.mouse.down();
    await page.mouse.move(end.x - 8, end.y, { steps: 4 });
    await expect(hint).toHaveCount(0);
    await page.mouse.up();
    await expect(restore).toBeVisible();
    await expect(popover).toHaveCount(0);
    await expect(bench(page).getByRole('alert')).toHaveCount(0);

    // An end dropped off the plate's solid part is refused, by name, and goes back.
    await page.mouse.move(middle.x, middle.y);
    await expect(hint).toBeVisible();
    await page.mouse.move(end.x - 8, end.y);
    await page.mouse.down();
    await page.mouse.move(middle.x - 4, middle.y, { steps: 4 });
    await page.mouse.up();
    await expect(bench(page).getByRole('alert')).toContainText('Raised bridge 1 was not changed.');
    await expect(popover).toHaveCount(0);
    expect(problems).toEqual([]);
  });
}

test('3D offers the bridge under a resting pointer once the plate is rebuilt', async ({ page }) => {
  const mesh = await controlWorkerRequest(page, 'plateFile');
  const preview = await observePrintCanvas(page);
  await page.goto('/');
  await showRaisedPlate(page);
  await showView(page, '3D');
  await bench(page).getByRole('button', { name: 'Fit part', exact: true }).click();
  const popover = bridgeDialog(page);
  const hint = page.getByText('Drag an end to move it, or click to edit', { exact: true });
  await settings(page)
    .getByRole('region', { name: 'Bridges' })
    .getByRole('button', { name: /^1 · Raised bridge/ })
    .click();
  await expect.poll(async () => (await preview.handles()).count).toBeGreaterThan(0);
  const middle = await preview.handles();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);

  // Drag an end, and leave the pointer on the bridge while its new mesh is made.
  await page.mouse.move(middle.x, middle.y);
  await expect(hint).toBeVisible();
  await page.mouse.move(middle.left.x + 2, middle.left.y);
  await mesh.hold();
  await page.mouse.down();
  await page.mouse.move(middle.left.x - 6, middle.left.y, { steps: 4 });
  await page.mouse.up();
  await mesh.held();
  await page.mouse.move(middle.x, middle.y);
  await expect(hint).toHaveCount(0);
  await mesh.release();
  await expect(hint).toBeVisible();

  // With its button held down, the pointer is busy and gets no offer.
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  await mesh.hold();
  await page.keyboard.press('Control+z');
  await mesh.held();
  await expect(hint).toHaveCount(0);
  await page.mouse.down();
  await mesh.release();
  await expect(model).toHaveAttribute('aria-busy', 'false');
  await page.evaluate(
    () => new Promise((done) => requestAnimationFrame(() => setTimeout(done, 50)))
  );
  await expect(hint).toHaveCount(0);
  await page.mouse.up();
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');

  // Once it has left the view, there is nothing to offer.
  await mesh.hold();
  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' }).click();
  await mesh.held();
  await mesh.release();
  await expect(model).toHaveAttribute('aria-busy', 'false');
  await expect(hint).toHaveCount(0);
});

test('a bridge is chosen and removed with the Delete key in the 3D view', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  await artworkPaints(page);
  await showView(page, '3D');
  await expectView(page, '3D');
  const model = bench(page).getByRole('application', {
    name: 'Print bed'
  });
  await expect(model).toHaveAttribute('aria-busy', 'false');

  const two = bench(page).getByText('2 raised bridges', { exact: true });
  await expect(two).toBeVisible();
  await settings(page)
    .getByRole('region', { name: 'Bridges' })
    .getByRole('button', { name: /^1 · Raised bridge/ })
    .click();
  const popover = bridgeDialog(page);
  await expect(popover).toBeVisible();
  await expectView(page, '3D');

  await page.keyboard.press('Delete');
  await expect(popover).toHaveCount(0);
  await expect(bench(page).getByText('1 raised bridge', { exact: true })).toBeVisible();
  await expect(bench(page).getByText('1 island with one bridge towards the rim')).toBeVisible();
  await expectView(page, '3D');
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(two).toBeVisible();
  expect(problems).toEqual([]);
});

test('Escape during a drag puts the end back, then closes the editor and returns focus', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  const restore = settings(page).getByRole('button', { name: 'Restore suggestions' });
  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  await expect(first).toBeEnabled();
  await first.click();
  const popover = bridgeDialog(page);
  await expect(popover).toBeVisible();

  const handle = bench(page).locator('g.handle').first();
  const knob = handle.locator('.knob');
  const path = (await knob.getAttribute('d')) ?? '';
  const box = await handle.boundingBox();
  if (!box) throw new Error('The bridge handle has no box.');
  const from = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x + 12, from.y + 4, { steps: 3 });
  await expect(knob).not.toHaveAttribute('d', path);
  await page.keyboard.press('Escape');
  await expect(knob).toHaveAttribute('d', path);
  await page.mouse.up();
  // The editor stays open, and nothing was moved.
  await expect(popover).toBeVisible();
  await expect(restore).toHaveCount(0);

  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  await expect(first).toBeFocused();
  expect(problems).toEqual([]);
});

test('a bridge end that misses the plate can still be dragged', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  await addPrint(page).hover();
  await expect(addBridge(page)).toBeEnabled();
  await addBridge(page).click();
  await bench(page).getByText('Enter end coordinates', { exact: true }).click();
  // A point in an opening, found from the drawn material, in millimetres with y up.
  const open = await bench(page)
    .locator('svg.plate')
    .evaluate((svg: SVGSVGElement) => {
      const material = new Path2D(svg.querySelector('path.material')?.getAttribute('d') ?? '');
      const context = document.createElement('canvas').getContext('2d');
      const { width, height } = svg.viewBox.baseVal;
      for (let y = height * 0.3; y < height * 0.7; y += 0.25)
        for (let x = width * 0.3; x < width * 0.7; x += 0.25)
          if (context && !context.isPointInPath(material, x, y, 'evenodd'))
            return { x, y: height - y };
      return undefined;
    });
  if (!open) throw new Error('The plate has no opening to test with.');
  await bench(page).getByLabel('End 1 X (mm)').fill('1');
  await bench(page).getByLabel('End 1 Y (mm)').fill('1');
  await bench(page).getByLabel('End 2 X (mm)').fill(open.x.toFixed(2));
  await bench(page).getByLabel('End 2 Y (mm)').fill(open.y.toFixed(2));

  const missed = bench(page).locator('g.handle').nth(1);
  await expect(missed).toHaveClass(/invalid/);
  const knob = missed.locator('.knob');
  const path = (await knob.getAttribute('d')) ?? '';
  const box = await missed.boundingBox();
  if (!box) throw new Error('The handle has no box.');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + box.width / 2 + 10, box.y + box.height / 2, { steps: 3 });
  await page.mouse.up();
  await expect(knob).not.toHaveAttribute('d', path);
  expect(problems).toEqual([]);
});

test('turning the 3D view keeps the bridge editor open, and a click away closes it', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await showRaisedPlate(page);
  await showView(page, '3D');
  const model = bench(page).getByRole('application', {
    name: 'Print bed'
  });
  await expect(model).toHaveAttribute('aria-busy', 'false');
  const listed = settings(page)
    .getByRole('region', { name: 'Bridges' })
    .getByRole('button', { name: /^1 · Raised bridge/ });
  await listed.click();
  const popover = bridgeDialog(page);
  await expect(popover).toBeVisible();

  // Turn the view from an empty area below the floating controls.
  const box = await model.boundingBox();
  if (!box) throw new Error('The 3D view has no box.');
  await page.mouse.move(box.x + 12, box.y + 100);
  await page.mouse.down();
  await page.mouse.move(box.x + 80, box.y + 40, { steps: 5 });
  await page.mouse.up();
  await expect(popover).toBeVisible();
  // A turn that ends where it began is still a turn, not a click away.
  await page.mouse.down();
  await page.mouse.move(box.x + 20, box.y + 90, { steps: 4 });
  await page.mouse.move(box.x + 81, box.y + 40, { steps: 4 });
  await page.mouse.up();
  await expect(popover).toBeVisible();

  await page.mouse.click(box.x + 12, box.y + box.height / 2);
  await expect(popover).toHaveCount(0);
  await expect(model).toBeFocused();

  // Escape closes it too, and gives focus back to what opened it.
  await listed.click();
  await expect(popover).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(popover).toHaveCount(0);
  await expect(listed).toBeFocused();
  expect(problems).toEqual([]);
});

test('a click away closes the 3D bridge editor while a change is checked', async ({ page }) => {
  const check = await controlWorkerRequest(page, 'supportIssue');
  await page.goto('/');
  await showRaisedPlate(page);
  await showView(page, '3D');
  const model = bench(page).getByRole('application', {
    name: 'Print bed'
  });
  await expect(model).toHaveAttribute('aria-busy', 'false');
  await settings(page)
    .getByRole('region', { name: 'Bridges' })
    .getByRole('button', { name: /^1 · Raised bridge/ })
    .click();
  const popover = bridgeDialog(page);
  await popover.getByLabel('Width (mm)').fill('1.4');
  await check.hold();
  await popover.getByRole('button', { name: 'Apply to this bridge', exact: true }).click();
  await check.held();
  const box = await model.boundingBox();
  if (!box) throw new Error('The 3D view has no box.');
  await page.mouse.click(box.x + 12, box.y + box.height / 2);
  await expect(popover).toHaveCount(0);
  await check.release();
});

test('3D move mode keeps the customised bridge’s landing width', async ({ page }) => {
  const preview = await observePrintCanvas(page);
  await page.goto('/');
  await showRaisedPlate(page);
  const supports = settings(page).getByRole('region', { name: 'Bridges', exact: true });
  await supports.getByText('Raised bridge defaults', { exact: true }).click();
  await supports.getByLabel('Chamfer feet where they fit').uncheck();
  const first = supports.getByRole('button', { name: /^1 · Raised bridge/ });
  const editor = bridgeDialog(page);
  const handles = async () => (await preview.handles()).count;

  await showView(page, '3D');
  await bench(page).getByRole('button', { name: 'Fit part', exact: true }).click();
  await expect(preview.canvas).toBeVisible();
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  await expect(model).toHaveAttribute('data-stale', 'false');
  await model.press('+');
  await model.press('+');
  await first.click();
  await expect(editor.getByLabel('Width (mm)')).toHaveValue('1.6');
  await expect.poll(handles).toBeGreaterThan(20);
  const defaultCount = await handles();
  await editor.getByLabel('Width (mm)').fill('0.9');
  await editor.getByRole('button', { name: 'Apply to this bridge', exact: true }).click();
  await expect(editor).toHaveCount(0);
  await expect(first).toBeEnabled();
  await expect(model).toHaveAttribute('data-stale', 'false');

  // The manual camera stays in place while the mesh rebuilds.
  await first.click();
  await expect(editor.getByLabel('Width (mm)')).toHaveValue('0.9');
  await expect.poll(handles).toBeGreaterThan(20);
  const before = await handles();
  expect(before).toBeLessThan(defaultCount * 0.9);
  await editor.getByRole('button', { name: 'Move ends', exact: true }).click();
  await expect(bench(page).getByRole('status')).toContainText('Adjust the ends');
  await expect.poll(async () => Math.abs((await handles()) - before) / before).toBeLessThan(0.2);
});

test('toggling the default chamfer keeps the bridge list and sidebar steady during a rebuild', async ({
  page
}) => {
  const drawing = await controlWorkerRequest(page, 'plateDrawing');
  await page.goto('/');
  await showRaisedPlate(page);
  const supports = settings(page).getByRole('region', { name: 'Bridges', exact: true });
  const chamfer = supports.getByLabel('Chamfer feet where they fit');
  const first = supports.getByRole('button', { name: /^1 · Raised bridge/ });
  await expect(chamfer).toBeChecked();
  await expect(first).toBeEnabled();
  await chamfer.scrollIntoViewIfNeeded();
  const before = await first.boundingBox();
  await drawing.hold();
  await chamfer.uncheck();
  await drawing.held();
  await expect(first).toBeVisible();
  await expect(first).toBeDisabled();
  const pending = await first.boundingBox();
  expect(pending?.y).toBe(before?.y);
  expect(pending?.height).toBe(before?.height);
  await drawing.release();
  await expect(first).toBeEnabled();
  await expect(chamfer).toBeFocused();
});

test('the colour controls sit in the artwork panel and change the number of paints', async ({
  page
}) => {
  await page.goto('/');
  const photo = fileURLToPath(
    new URL('../../fixtures/reference/plates-photo.png', import.meta.url)
  );
  await workspaceReady(page);
  await page.getByRole('button', { name: 'Tile grid', exact: true }).click();
  await page.getByLabel('Picture file', { exact: true }).setInputFiles(photo);
  await expect(page.getByRole('img', { name: 'The chart, 34 by 23 tiles' })).toBeVisible();

  await openSection(artwork(page), 'Colours');
  const colours = artwork(page).getByRole('region', { name: 'Colours' });
  const modes = colours.getByRole('group', { name: 'Colour mode' });
  await expect(modes.getByRole('button', { name: 'Colour', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(modes.getByRole('button', { name: 'Grey', exact: true })).toBeVisible();
  await expect(modes.getByRole('button', { name: 'B & W', exact: true })).toBeVisible();
  await expect(colours.getByLabel('Canvas colour')).toBeVisible();
  // They no longer belong to the settings.
  await openSection(settings(page), 'Tile sizing');
  await expect(settings(page).getByLabel('Most paints')).toHaveCount(0);
  await expect(settings(page).getByRole('group', { name: 'Colour mode' })).toHaveCount(0);

  const most = colours.getByLabel('Most paints', { exact: true });
  const many = await page.getByText(/ tiles · \d+ in all · \d+ paints ·/).textContent();
  await most.fill('3');
  const fewer = page.getByText(/ tiles · \d+ in all · 3 paints ·/);
  await expect(fewer).toBeVisible();
  expect(many).toContain(' · 16 paints ·');
  await modes.getByRole('button', { name: 'B & W', exact: true }).click();
  await expect(page.getByText(/ tiles · \d+ in all · 2 paints ·/)).toBeVisible();
  await expect(most).toBeDisabled();
});

test('the highlights stay chosen across views, and the canvas controls explain the view', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await showBedTop(page);
  const islands = bench(page).getByRole('checkbox', { name: /^Islands\b/ });
  await islands.uncheck();
  await showView(page, 'Spray preview');
  await showBedTop(page);
  await expect(islands).not.toBeChecked();
  await showView(page, '3D');
  await expect(islands).not.toBeChecked();
  await showView(page, 'Top');
  await expect(islands).not.toBeChecked();

  const controls = bench(page).getByRole('group', { name: 'View controls' });
  const help = controls.getByRole('button', { name: 'How to move around this view' });
  const canvas = page.getByRole('application', { name: 'Print bed' });
  const description = canvas.locator(':scope').evaluate((element) => {
    const id = element.getAttribute('aria-describedby') ?? '';
    return document.getElementById(id)?.textContent.trim();
  });
  expect(await description).toMatch(/^Drag to pan, scroll or pinch to zoom/);
  await expect(help).toHaveAttribute('aria-expanded', 'false');
  await help.click();
  await expect(help).toHaveAttribute('aria-expanded', 'true');
  await expect(controls.getByText(/^Drag to pan, scroll or pinch to zoom/)).toBeVisible();
  await help.press('Escape');
  await expect(help).toHaveAttribute('aria-expanded', 'false');
  for (const name of ['Zoom out', 'Zoom in', 'Reset view']) {
    await expect(controls.getByRole('button', { name, exact: true })).toBeEnabled();
  }
});

test('the keyed 3D preview and print files follow the chosen paint order', async ({ page }) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await workspaceReady(page);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40">
    <path fill="#1d2f5c" d="M0 0H30V40H0Z"/><path fill="#c6532d" d="M30 0H60V40H30Z"/></svg>`;
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'two-paints.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(svg)
  });
  const registration = settings(page).getByText('Plate & registration', { exact: true });
  const finishing = settings(page).getByText('Detail & finishing', { exact: true });
  await registration.click();
  await page.getByRole('checkbox', { name: 'Use a keyed frame' }).check();
  await artworkPaints(page);
  await page.getByRole('button', { name: 'RAL Classic', exact: true }).click();
  await finishing.click();
  await page.getByRole('button', { name: 'RAL code', exact: true }).click();
  await page.getByLabel('Chamfer (mm)').fill('0.4');
  await page.getByLabel('Overlap (mm)').fill('0.2');
  await artworkPaints(page);
  // Lightest first unless chosen otherwise: the orange is the first coat.
  const lightest = page.getByText(
    'Lightest first: each darker coat covers the edges of the lighter ones.'
  );
  await expect(lightest).toBeVisible();
  await page.getByRole('button', { name: /^Paint 1, #1D2F5C,/ }).click();
  await page.getByRole('button', { name: 'Move coat earlier' }).click();
  await expect(
    page.getByText('Coats in your order. Lightest first usually covers best.')
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'Lightest first', exact: true })).toBeVisible();

  await showView(page, 'Spray preview');
  const result = page.getByRole('img', {
    name: 'Spray preview from the openings at the work face'
  });
  const coats = result.locator('path[data-paint]');
  await expect(coats).toHaveCount(2);
  await expect(coats.first()).toHaveAttribute('data-paint', '0');
  await expect(coats.last()).toHaveAttribute('data-paint', '1');
  await page.getByRole('combobox', { name: 'Coats shown' }).selectOption({ label: 'Coat 1' });
  await expect(coats).toHaveCount(1);
  await expect(coats.first()).toHaveAttribute('data-paint', '0');
  await expect(coats.first()).not.toHaveAttribute('fill', '#1d2f5c');

  await showBedTop(page);
  await bench(page).getByRole('checkbox', { name: 'Show spray preview alongside' }).check();
  await showView(page, '3D');
  const exploded = page.getByRole('button', { name: 'Exploded', exact: true });
  await expect(exploded).toBeEnabled();
  const model = page.getByRole('application', { name: 'Print bed' });
  await expect(model).toHaveAttribute('aria-busy', 'false');
  const canvas = model.locator('canvas');
  const seated = await canvas.screenshot();
  // Measure the silhouette on the flat canvas background to check zoom direction.
  const modelArea = (png: Buffer) =>
    page.evaluate(async (base64) => {
      const image = new Image();
      image.src = `data:image/png;base64,${base64}`;
      await image.decode();
      const bitmap = new OffscreenCanvas(image.naturalWidth, image.naturalHeight);
      const context = bitmap.getContext('2d');
      if (!context) throw new Error('Could not read the model screenshot');
      context.drawImage(image, 0, 0);
      const { data } = context.getImageData(0, 0, bitmap.width, bitmap.height);
      const background = (4 * bitmap.width + Math.floor(bitmap.width / 2)) * 4;
      const [red, green, blue] = data.subarray(background, background + 3);
      let pixels = 0;
      for (let i = 0; i < data.length; i += 4) {
        if (data[i] !== red || data[i + 1] !== green || data[i + 2] !== blue) pixels++;
      }
      return pixels;
    }, png.toString('base64'));
  const originalArea = await modelArea(seated);
  await model.press('+');
  expect(await modelArea(await canvas.screenshot())).toBeGreaterThan(originalArea);
  await model.press('0');
  await model.press('-');
  expect(await modelArea(await canvas.screenshot())).toBeLessThan(originalArea);
  await model.press('0');
  await exploded.click();
  expect(await canvas.screenshot()).not.toEqual(seated);
  await expect(result).toBeVisible();

  await exportButton(page).click();
  const parts = page.getByRole('region', { name: 'Individual parts' });
  await expect(parts.getByRole('list').getByRole('listitem').first()).toContainText('Plate 1');
  expect(
    await savedName(page, () => parts.getByRole('button', { name: 'Save frame STL' }).click())
  ).toBe('two-paints-registration-frame.stl');
  expect(
    await savedName(page, () =>
      parts.getByRole('button', { name: 'Save plate 2, #C6532D' }).click()
    )
  ).toBe('two-paints-plate-02-c6532d.stl');

  const file = page.waitForEvent('download');
  await page.getByRole('button', { name: 'Download project', exact: true }).click();
  const design = await file;
  await startNew(page);
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: design.suggestedFilename(),
    mimeType: 'application/json',
    buffer: await readFile(await design.path())
  });
  await registration.click();
  await finishing.click();
  await expect(page.getByRole('checkbox', { name: 'Use a keyed frame' })).toBeChecked();
  await expect(page.getByLabel('Chamfer (mm)')).toHaveValue('0.4');
  await expect(page.getByLabel('Overlap (mm)')).toHaveValue('0.2');
  await expect(page.getByRole('button', { name: 'RAL code', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await showView(page, 'Spray preview');
  await expect(coats.first()).toHaveAttribute('data-paint', '0');
  // Back to lightest first in one step.
  await artworkPaints(page);
  await page.getByRole('button', { name: 'Lightest first', exact: true }).click();
  await expect(lightest).toBeVisible();
  await expect(coats.first()).toHaveAttribute('data-paint', '1');
  expect(problems).toEqual([]);
});

test('the 3D preview marks the old frame as stale while the new mesh loads', async ({ page }) => {
  await page.addInitScript(() => {
    let release: (() => void) | undefined;
    document.addEventListener('release-print-geometry', () => {
      document.documentElement.removeAttribute('data-hold-plate-file');
      release?.();
      release = undefined;
    });
    window.Worker = class extends Worker {
      override postMessage(
        message: { request?: { kind?: string } },
        options: StructuredSerializeOptions | Transferable[] = []
      ): void {
        const forward = (): void => {
          if (Array.isArray(options)) super.postMessage(message, options);
          else super.postMessage(message, options);
        };
        const root = document.documentElement;
        if (message.request?.kind === 'plateFile' && root.hasAttribute('data-hold-plate-file')) {
          release = forward;
          root.setAttribute('data-hold-plate-file', 'held');
        } else forward();
      }
    };
  });
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await settings(page).getByText('Plate & registration', { exact: true }).click();
  const frame = page.getByRole('checkbox', { name: 'Use a keyed frame' });
  await frame.check();
  await showBedTop(page);
  await showView(page, '3D');
  const exploded = page.getByRole('button', { name: 'Exploded', exact: true });
  await expect(exploded).toBeVisible();
  const model = page.getByRole('application', { name: 'Print bed' });
  await expect(model).toHaveAttribute('aria-busy', 'false');
  await page.evaluate(() => {
    document.documentElement.setAttribute('data-hold-plate-file', 'yes');
  });
  await frame.uncheck();
  await expect(page.locator('html')).toHaveAttribute('data-hold-plate-file', 'held');
  await expect(exploded).toHaveCount(0);
  await expect(model).toHaveAttribute('aria-busy', 'true');
  await expect(model).toHaveAttribute('data-stale', 'true');
  await page.evaluate(() => document.dispatchEvent(new Event('release-print-geometry')));
  await expect(model).toHaveAttribute('aria-busy', 'false');
});

test('Top and 3D keep their own fit targets and manual views', async ({ page }) => {
  const mesh = await controlWorkerRequest(page, 'plateFile');
  const preview = await observePrintCanvas(page);
  await page.goto('/');
  await showRaisedPlate(page);
  const fitBed = bench(page).getByRole('button', { name: 'Fit bed', exact: true });
  const fitPart = bench(page).getByRole('button', { name: 'Fit part', exact: true });
  await fitPart.click();
  const top = bench(page).getByRole('application', { name: 'Print bed' });
  const topScene = top.locator('.scene');
  await top.press('+');
  const topTransform = await topScene.evaluate((element) => element.style.transform);
  expect(topTransform).toContain('scale(1.22)');

  await showView(page, '3D');
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  await expect(model).toHaveAttribute('data-stale', 'false');
  await expect(fitBed).toHaveAttribute('aria-pressed', 'true');
  await preview.canvas.evaluate((node) => {
    node.dataset.originalPreview = 'yes';
  });
  const fitted = await preview.frame();
  await model.press('ArrowLeft');
  await expect(fitBed).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(preview.frame).not.toBe(fitted);
  const steered = await preview.frame();

  await mesh.hold();
  await showView(page, 'Top');
  await expect(bench(page).locator('svg.plate')).toBeVisible();
  expect(await topScene.evaluate((element) => element.style.transform)).toBe(topTransform);
  await fitBed.click();
  await expect(fitBed).toHaveAttribute('aria-pressed', 'true');
  await showView(page, '3D');
  await expect(model).toHaveAttribute('data-stale', 'false');
  await expect(preview.canvas).toHaveAttribute('data-original-preview', 'yes');
  await expect(fitBed).toHaveAttribute('aria-pressed', 'false');
  await expect.poll(preview.frame).toBe(steered);
  await fitPart.click();
  await expect(fitPart).toHaveAttribute('aria-pressed', 'true');
  await showView(page, 'Top');
  await expect(fitBed).toHaveAttribute('aria-pressed', 'true');
  await expect(page.locator('html')).toHaveAttribute('data-hold-worker-request', 'next');
  await mesh.release();
});

test('returning to 3D retries a failed mesh but leaves an in-flight request alone', async ({
  page
}) => {
  const mesh = await controlWorkerRequest(page, 'plateFile');
  await page.goto('/');
  await openRaisedText(page);
  // Top can use the drawing without requesting a footprint STL of its own.
  await expect(settings(page).getByRole('button', { name: /^1 · Raised bridge/ })).toBeEnabled();
  // The initial Print bed view can start the 3D request as soon as it opens.
  await mesh.hold();
  await showView(page, 'Print bed');
  await mesh.held();
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  const failed = bench(page).getByText('Could not load the 3D preview.', { exact: false });
  await expect(model).toHaveAttribute('aria-busy', 'true');
  await showView(page, 'Top');
  await showView(page, '3D');
  await mesh.reject();
  await expect(failed).toBeVisible();
  await expect(model).toHaveAttribute('data-stale', 'true');
  await mesh.expectCount(1);

  await showView(page, 'Top');
  await expect(bench(page).locator('svg.plate')).toBeVisible();
  await mesh.hold();
  await showView(page, '3D');
  await mesh.held();
  await expect(failed).toHaveCount(0);
  await expect(model).toHaveAttribute('aria-busy', 'true');
  await mesh.release();
  await expect(model).toHaveAttribute('data-stale', 'false');
  await mesh.expectCount(2);
});

test('3D issue highlights wait for the matching plate mesh', async ({ page }) => {
  const mesh = await controlWorkerRequest(page, 'plateFile');
  const preview = await observePrintCanvas(page);
  await page.goto('/');
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40">
    <path fill="#1d2f5c" d="M2 2H28V38H2Z"/>
    <path fill="#c6532d" fill-rule="evenodd" d="M32 2H58V38H32Z M38 8H52V32H38Z"/>
  </svg>`;
  await workspaceReady(page);
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'island-paints.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(svg)
  });
  await showView(page, 'Print bed');
  const part = bench(page).getByRole('combobox', { name: 'Part on the bed' });
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  await expect(part.locator('option:checked')).toContainText('#1D2F5C');
  await expect(model).toHaveAttribute('data-stale', 'false');
  await mesh.hold();
  await part.selectOption({ label: 'Coat 1 · Plate 2 · #C6532D' });
  await mesh.held();

  // The new drawing already exists, even though the new mesh is still held.
  await showView(page, 'Top');
  await expect(bench(page).locator('svg.plate path.islands')).toHaveAttribute('d', /^M/);
  await showView(page, '3D');
  await expect(model).toHaveAttribute('data-stale', 'true');
  const stale = await preview.frame();
  const islands = bench(page).getByRole('checkbox', { name: 'Islands', exact: true });
  await expect(islands).toBeChecked();
  expect(await preview.islandPixels()).toBe(0);
  await islands.uncheck();
  expect(await preview.frame()).toBe(stale);

  await mesh.release();
  await expect(model).toHaveAttribute('data-stale', 'false');
  expect(await preview.islandPixels()).toBe(0);
  await islands.check();
  await expect.poll(preview.islandPixels).toBeGreaterThan(20);
});

test('the top preview clears bridge tools and reports a pending rebuild when bridges are disabled', async ({
  page
}) => {
  const build = await controlWorkerRequest(page, 'freeform');
  await page.goto('/');
  await showRaisedPlate(page);
  const first = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
  await expect(first).toBeVisible();
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit', exact: true });
  const verdict = fit.getByText('Fits as drawn', { exact: true });
  await expect(verdict).toBeVisible();

  await build.hold();
  await settings(page).getByRole('button', { name: 'None', exact: true }).click();
  await build.held();
  await expect(first).toHaveCount(0);
  await addPrint(page).hover();
  await expect(addBridge(page)).toHaveCount(0);
  await expect(fit.getByText('Checking the latest parts against this bed…')).toBeVisible();
  await expect(verdict).toHaveCount(0);
  await build.release();
  await expect(verdict).toBeVisible();
  await showView(page, '3D');
  await expect(bench(page).getByRole('application', { name: 'Print bed' })).toHaveAttribute(
    'aria-busy',
    'false'
  );
  await addPrint(page).hover();
  await expect(addBridge(page)).toHaveCount(0);
});

test('the painted result shows all remaining coats when a step disappears', async ({ page }) => {
  await page.goto('/');
  await workspaceReady(page);
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" width="60mm" height="40mm" viewBox="0 0 60 40">
    <path fill="#1d2f5c" d="M0 0H20V40H0Z"/>
    <path fill="#c6532d" d="M20 0H40V40H20Z"/>
    <path fill="#edd4a8" d="M40 0H60V40H40Z"/>
  </svg>`;
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'three-paints.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(svg)
  });
  await showView(page, 'Spray preview');
  const steps = page.getByRole('combobox', { name: 'Coats shown' });
  await steps.selectOption({ label: 'Coat 2' });
  await artworkPaints(page);
  await page.getByRole('checkbox', { name: /^Stencil for paint \d+, #EDD4A8$/ }).uncheck();
  await expect(steps.locator('option')).toHaveCount(2);
  await expect(steps.locator('option:checked')).toHaveText('All coats');
  const result = page.getByRole('img', {
    name: 'Spray preview from the openings at the work face'
  });
  await expect(result.locator('path[data-paint]')).toHaveCount(2);
});

test('replacing a picture starts fresh undo history for the fitted artwork', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await openSection(settings(page), 'Stencil mode');
  await settings(page).getByRole('button', { name: 'Free-form', exact: true }).click();
  await settings(page).getByText('Plate & registration', { exact: true }).click();
  const frame = page.getByRole('checkbox', { name: 'Use a keyed frame' });
  await frame.check();
  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
  await expect(undo).toBeEnabled();
  await artworkPaints(page);
  await page.getByRole('button', { name: /^Paint 2,/ }).click();
  await page.getByRole('button', { name: 'Move coat earlier' }).click();

  await page
    .getByLabel('Picture file', { exact: true })
    .setInputFiles(fileURLToPath(new URL('../../fixtures/pixel-art/fox.png', import.meta.url)));
  await page
    .getByRole('dialog', { name: 'Open “fox”' })
    .getByRole('button', { name: 'Replace artwork', exact: true })
    .click();
  await openSection(artwork(page), 'Artwork');
  await expect(page.getByText('fox.png', { exact: true })).toBeVisible();
  await expect(frame).not.toBeChecked();
  await expect(undo).toBeDisabled();
  await expect(page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' })).toBeDisabled();
});

test('replacing a raster picture keeps settings-only undo', async ({ page }) => {
  const write = await controlWorkerRequest(page, 'projectFile');
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await write.hold();
  await openSection(settings(page), 'Tile sizing');
  const tile = page.getByLabel('Tile (mm)', { exact: true });
  await tile.fill('6');
  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
  await expect(undo).toBeEnabled();

  await page
    .getByLabel('Picture file', { exact: true })
    .setInputFiles(fileURLToPath(new URL('../../fixtures/pixel-art/fox.png', import.meta.url)));
  const dialog = page.getByRole('dialog', { name: 'Open “fox”' });
  await expect(dialog).toBeVisible();
  await write.held();
  // Saving the draft already in this tab should not invalidate confirmation.
  await write.release();
  await saved(page);
  await dialog.getByRole('button', { name: 'Replace artwork', exact: true }).click();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('fox.png', { exact: true })).toBeVisible();
  await expect(undo).toBeEnabled();
  await undo.click();
  await expect(tile).toHaveValue('5');
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('fox.png', { exact: true })).toBeVisible();
});

const sizingButton = (page: Page, name: string) =>
  settings(page).getByRole('button', { name, exact: true });

async function replacePicture(page: Page, file: string): Promise<void> {
  const chooser = page.waitForEvent('filechooser');
  await openSection(artwork(page), 'Picture');
  await page.getByRole('button', { name: 'Replace', exact: true }).click();
  await (await chooser).setFiles(fileURLToPath(new URL(file, import.meta.url)));
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText(file.split('/').at(-1) ?? '', { exact: true })).toBeVisible();
  await openSection(settings(page), 'Tile sizing');
}

test('a replacement picture of another kind gets its own sizing unless the sizing was picked', async ({
  page
}) => {
  await page.goto('/');
  await openFittedPicture(page);
  await openSection(settings(page), 'Tile sizing');
  await expect(sizingButton(page, 'Fit to bed')).toHaveAttribute('aria-pressed', 'true');
  // A pick that is undone is not a choice any more.
  await sizingButton(page, 'Per pixel').click();
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(sizingButton(page, 'Fit to bed')).toHaveAttribute('aria-pressed', 'true');
  // 240 by 160 pixels would make tiles of under a millimetre on the bed: a photo.
  await replacePicture(page, '../../fixtures/reference/plates-photo.png');
  await expect(sizingButton(page, 'Resample')).toHaveAttribute('aria-pressed', 'true');
  // A sizing the person picks stays with the next picture.
  await sizingButton(page, 'Per pixel').click();
  await replacePicture(page, '../../fixtures/pixel-art/fox.png');
  await expect(page.getByRole('img', { name: 'The chart, 22 by 22 tiles' })).toBeVisible();
  await expect(sizingButton(page, 'Per pixel')).toHaveAttribute('aria-pressed', 'true');
});

test('a sizing that undo brings back is still the one the person picked', async ({ page }) => {
  await page.goto('/');
  await openFittedPicture(page);
  await openSection(settings(page), 'Tile sizing');
  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
  await sizingButton(page, 'Per pixel').click();
  // Each pick is a step of its own.
  await expect(undo).toBeEnabled();
  await sizingButton(page, 'Resample').click();
  await undo.click();
  await expect(sizingButton(page, 'Per pixel')).toHaveAttribute('aria-pressed', 'true');
  await replacePicture(page, '../../fixtures/reference/plates-photo.png');
  await expect(sizingButton(page, 'Per pixel')).toHaveAttribute('aria-pressed', 'true');
});

test('a replacement picture of the same kind keeps the sizing of its preset', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Tile grid', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Choose artwork…' }).click();
  await (await chooser).setFiles(IMAGE);
  await openSection(settings(page), 'Tile sizing');
  await expect(sizingButton(page, 'Resample')).toHaveAttribute('aria-pressed', 'true');
  // Both pictures are pixel art, so the sizing the preset gave stays.
  await replacePicture(page, '../../fixtures/pixel-art/fox.png');
  await expect(sizingButton(page, 'Resample')).toHaveAttribute('aria-pressed', 'true');
});

test('a picture can switch modes and be saved with an unfinished setting in the other mode', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openPicture(page);
  const chart = page.getByRole('img', { name: 'The chart, 8 by 6 tiles' });
  await expect(chart).toBeVisible();

  await openSection(settings(page), 'Stencil mode');
  const modes = page.getByRole('group', { name: 'Stencil mode' });
  await modes.getByRole('button', { name: 'Free-form' }).click();
  await expect(bench(page).getByRole('status')).toHaveText(/200 × 150 mm · 5 paints · 4 plates/);
  await openSection(settings(page), 'Artwork size');
  await expect(page.getByRole('img', { name: 'Artwork reduced to its paints' })).toBeVisible();

  const width = page.getByLabel('Width (mm)', { exact: true });
  await width.fill('160');
  await expect(bench(page).getByRole('status')).toContainText('160 × 120 mm');
  await width.fill('');
  await expect(page.getByRole('alert')).toHaveText('The width must be between 1 and 10000 mm.');
  await modes.getByRole('button', { name: 'Tiles', exact: true }).click();
  await expect(chart).toBeVisible();
  await expect(page.getByRole('alert')).toHaveCount(0);
  await openSection(settings(page), 'Tile sizing');
  await expect(page.getByRole('button', { name: 'Per pixel' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByRole('region', { name: 'Could not save in this browser' })).toContainText(
    'Check the Free-form settings before saving.'
  );

  const design = await downloadProject(page);
  const buffer = await readFile(await design.path());
  const confirm = page.waitForEvent('dialog').then(async (prompt) => {
    await prompt.accept();
    return prompt.message();
  });
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles({
    name: 'Recovered chart.stencilator',
    mimeType: 'application/json',
    buffer
  });
  expect(await confirm).toContain('Leave it without saving');
  await expect(projectTitle(page, 'Recovered chart')).toBeVisible();
  await expect(chart).toBeVisible();
  await modes.getByRole('button', { name: 'Free-form' }).click();
  await expect(width).toHaveValue('160');
  await expect(page.getByRole('alert')).toHaveCount(0);
  expect(problems).toEqual([]);
});

test('pasting into a text field keeps the artwork and a separate project leaves the text intact', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await openText(page);
  const typed = page.getByRole('textbox', { name: 'Text', exact: true });
  await typed.fill('PAINT');

  await typed.evaluate((element, base64) => {
    const bytes = Uint8Array.from(atob(base64), (character) => character.charCodeAt(0));
    const clipboardData = new DataTransfer();
    clipboardData.items.add(new File([bytes], 'pasted.png', { type: 'image/png' }));
    element.dispatchEvent(new ClipboardEvent('paste', { clipboardData, bubbles: true }));
  }, readFileSync(IMAGE).toString('base64'));
  await expect(page.getByRole('dialog')).toHaveCount(0);
  await expect(typed).toHaveValue('PAINT');

  const picker = page.getByLabel('Picture file', { exact: true });
  await picker.setInputFiles(IMAGE);
  const dialog = page.getByRole('dialog', { name: 'Open “chart-0”' });
  await expect(dialog).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(typed).toHaveValue('PAINT');

  await picker.setInputFiles(IMAGE);
  await dialog.getByRole('button', { name: 'Start new project', exact: true }).click();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('chart-0.png', { exact: true })).toBeVisible();
  await projectButton(page).click();
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /^Text stencil/ })
    .click();
  await openSection(artwork(page), 'Artwork');
  await expect(typed).toHaveValue('PAINT');
  expect(problems).toEqual([]);
});

test('a sample is temporary until kept, and projects with the same artwork have separate histories', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Tile grid', exact: true }).click();
  await page.getByRole('button', { name: 'Try the fox' }).press('Enter');
  await expect(bench(page)).toBeFocused();
  const recent = await projects(page, 'Fox tile chart');
  await expect(
    recent.getByText('This sample is temporary until you keep it or make an edit.')
  ).toBeVisible();
  await expect(recent.getByRole('searchbox')).toHaveCount(0);
  await recent.getByRole('button', { name: 'Keep project' }).click();
  await page.keyboard.press('Escape');
  await saved(page);

  await startNew(page);
  await openFittedPicture(page);
  await renameProject(page, 'Garden sign');
  await openSection(settings(page), 'Tile sizing');
  const tile = page.getByLabel('Tile (mm)', { exact: true });
  const perPixel = settings(page).getByRole('button', { name: 'Per pixel', exact: true });
  await perPixel.click();
  await tile.fill('6');
  await showView(page, 'Print bed');
  await saved(page);
  await startNew(page);
  await openFittedPicture(page);
  await renameProject(page, 'Workshop sign');
  await expect(page.getByRole('button', { name: 'Undo (Ctrl+Z)' })).toBeDisabled();

  // Switch straight after an edit, while the other project is rebuilding.
  await perPixel.click();
  await tile.fill('8');
  const picker = await projects(page, 'Workshop sign');
  await picker.getByRole('searchbox').fill('garden');
  await expect(picker.getByRole('button', { name: /^Workshop sign/ })).toHaveCount(0);
  await picker.getByRole('button', { name: /^Garden sign/ }).click();
  await expect(tile).toHaveValue('6');
  await expectView(page, 'Print bed');
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(settings(page).getByRole('button', { name: 'Fit to bed' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await saved(page);
  await (
    await projects(page, 'Garden sign')
  )
    .getByRole('button', { name: /^Workshop sign/ })
    .click();
  await expect(tile).toHaveValue('8');
  const garden = await projects(page, 'Workshop sign');
  await garden.getByRole('button', { name: /^Garden sign/ }).click();
  await expect(projectTitle(page, 'Garden sign')).toBeVisible();
  await expect(garden).toBeHidden();
  await page.reload();
  await expect(projectTitle(page, 'Garden sign')).toBeVisible();
});

test('a saved project that fails to open can be retried from the Projects dialog', async ({
  page
}) => {
  await page.goto('/');
  await openText(page);
  await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
  await renameProject(page, 'Letter');
  await startNew(page);
  await openPicture(page);
  await saved(page);

  const font = '**/NotoSans-Bold-*.ttf';
  await page.route(font, (route) => route.fulfill({ status: 503 }));
  await page.reload();
  await openSection(settings(page), 'Tile sizing');
  const tile = page.getByLabel('Tile (mm)', { exact: true });
  await tile.fill('6');
  await saved(page);
  const picker = await projects(page, 'chart-0');
  const letter = picker.getByRole('button', { name: /^Letter/ });
  await letter.click();
  await expect(picker.getByRole('alert')).toHaveText(
    'The bundled font NotoSans-Bold.ttf could not be loaded.'
  );
  await expect(letter).toBeEnabled();

  // A failed switch must not let later, discarded edits leak into the saved project's history.
  await page.keyboard.press('Escape');
  await tile.fill('0');
  await expect(page.getByRole('region', { name: 'Could not save in this browser' })).toBeVisible();
  await page.unroute(font);
  await projects(page, 'chart-0');
  const confirmation = page.waitForEvent('dialog').then(async (prompt) => {
    expect(prompt.message()).toContain('Leave it without saving these changes?');
    await prompt.accept();
  });
  await Promise.all([letter.click(), confirmation]);
  await expect(picker).not.toBeVisible();
  await openSection(artwork(page), 'Artwork');
  await expect(page.getByRole('textbox', { name: 'Text', exact: true })).toHaveValue('O');

  await (await projects(page, 'Letter')).getByRole('button', { name: /^chart-0/ }).click();
  await expect(tile).toHaveValue('6');
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expect(tile).toHaveValue('5');
  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' }).click();
  await expect(tile).toHaveValue('6');
});

for (const [reason, contents] of Object.entries({
  'malformed JSON': 'not json',
  'unsupported version': '{"stencilator":999}',
  'invalid picture': '{"stencilator":1,"source":{"kind":"picture","data":"YmFkIGltYWdl"}}'
})) {
  test(`an unreadable project file (${reason}) leaves the open project in place`, async ({
    page
  }) => {
    await page.goto('/');
    await openPicture(page);
    await saved(page);
    const alert = page.getByRole('alert');
    await expect(alert).toHaveCount(0);
    await page.getByLabel('Stencilator project file').setInputFiles({
      name: 'Unreadable.stencilator',
      mimeType: 'application/json',
      buffer: Buffer.from(contents)
    });
    await expect(alert).toHaveText(
      'This project file could not be opened. It may be damaged or need a newer version of Stencilator.'
    );
    await expect(projectTitle(page, 'chart-0')).toBeVisible();
    await exportButton(page).click();
    await expect(page.getByRole('button', { name: /^Save stencil 1,/ })).toBeEnabled();
  });
}

test('the dedicated project picker rejects artwork without opening a new project', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await page.getByLabel('Stencilator project file', { exact: true }).setInputFiles(IMAGE);
  await expect(page.getByRole('alert')).toContainText('Choose a .stencilator project file.');
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
  const picker = await projects(page, 'chart-0');
  await expect(picker.getByRole('listitem')).toHaveCount(1);
});

test('the Replace picker rejects a valid project file without replacing or importing it', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const design = await downloadProject(page);
  const chooser = page.waitForEvent('filechooser');
  await openSection(artwork(page), 'Picture');
  await page.getByRole('button', { name: 'Replace', exact: true }).click();
  await (
    await chooser
  ).setFiles({
    name: 'Another project.Stencilator',
    mimeType: 'application/json',
    buffer: await readFile(await design.path())
  });

  await expect(page.getByRole('alert')).toHaveText(
    'Choose an image or SVG to replace the artwork. Use Import a project to open a .stencilator file.'
  );
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
  await expect((await projects(page, 'chart-0')).getByRole('listitem')).toHaveCount(1);
});

test('modal backdrop dismissal requires the same uncancelled pointer', async ({ page }) => {
  await page.goto('/');
  const dialog = await projects(page);
  const send = (steps: [type: string, pointerId: number, outside: boolean][]) =>
    dialog.evaluate((node, steps) => {
      const { left, top } = node.getBoundingClientRect();
      for (const [type, pointerId, outside] of steps) {
        node.dispatchEvent(
          new PointerEvent(type, {
            pointerId,
            pointerType: 'touch',
            bubbles: true,
            clientX: outside ? left - 1 : left + 10,
            clientY: outside ? top - 1 : top + 10
          })
        );
      }
    }, steps);

  // Another finger's release leaves the outside press waiting for its own release.
  await send([
    ['pointerdown', 1, false],
    ['pointerdown', 2, true],
    ['pointerup', 1, true]
  ]);
  await expect(dialog).toBeVisible();
  await send([['pointerup', 2, true]]);
  await expect(dialog).toHaveCount(0);

  // A cancelled outside press does not dismiss when it is released.
  await projects(page);
  await send([
    ['pointerdown', 3, true],
    ['pointercancel', 3, true],
    ['pointerup', 3, true]
  ]);
  await expect(dialog).toBeVisible();
});

test('the Projects dialog explains why opening is blocked during an STL export', async ({
  page
}) => {
  const stencil = await controlWorkerRequest(page, 'stencil');
  await page.goto('/');
  await openPicture(page);
  await renameProject(page, 'First chart');
  await startNew(page);
  await openPicture(page);
  await saved(page);

  await exportButton(page).click();
  await stencil.hold();
  const download = page.waitForEvent('download');
  await page.getByRole('button', { name: /^Save stencil 1,/ }).click();
  await stencil.held();

  const picker = await projects(page, 'chart-0');
  const first = picker.getByRole('button', { name: /^First chart/ });
  await first.click();
  await expect(picker.getByRole('alert')).toHaveText(OPEN_BUSY);
  await page.keyboard.press('Escape');
  await projects(page, 'chart-0');
  await picker.getByRole('button', { name: 'Import a project…' }).click();
  await expect(picker.getByRole('alert')).toHaveText(OPEN_BUSY);
  await page.keyboard.press('Escape');
  await projects(page, 'chart-0');
  // A file-picker result can also arrive after the export has started.
  await page.getByLabel('Stencilator project file').setInputFiles({
    name: 'Incoming.stencilator',
    mimeType: 'application/json',
    buffer: Buffer.from('not json')
  });
  await expect(picker.getByRole('alert')).toHaveText(OPEN_BUSY);

  await stencil.release();
  expect((await download).suggestedFilename()).toMatch(/\.stl$/);
  await first.click();
  await expect(projectTitle(page, 'First chart')).toBeVisible();
});

for (const withDraft of [false, true]) {
  test(
    withDraft
      ? 'a local edit made during an STL export survives a newer save from another tab'
      : 'a clean tab opens the newer save after its STL export',
    async ({ page, context }) => {
      await page.goto('/');
      await openPicture(page);
      await saved(page);
      const other = await context.newPage();
      await other.addInitScript(() => {
        let release: (() => void) | undefined;
        document.addEventListener('release-stencil', () => {
          release?.();
        });
        window.Worker = class extends Worker {
          override postMessage(
            message: { request?: { kind?: string } },
            options: StructuredSerializeOptions | Transferable[] = []
          ): void {
            if (message.request?.kind === 'stencil') {
              release = () => {
                if (Array.isArray(options)) super.postMessage(message, options);
                else super.postMessage(message, options);
              };
              document.documentElement.dataset.heldStencil = 'yes';
            } else if (Array.isArray(options)) super.postMessage(message, options);
            else super.postMessage(message, options);
          }
        };
      });
      await other.goto('/');
      await exportButton(other).click();
      const download = other.waitForEvent('download');
      await other.getByRole('button', { name: /^Save stencil 1,/ }).click();
      await expect(other.locator('html')).toHaveAttribute('data-held-stencil', 'yes');

      const size = 'Tile (mm)';
      await openSection(settings(page), 'Tile sizing');
      await page.getByLabel(size, { exact: true }).fill('6');
      await saved(page);
      await renameProject(page, 'Newer chart');
      const picker = await projects(other, 'chart-0');
      // The list has read the newer save, but the export still has the old project open.
      await expect(picker.getByRole('button', { name: /^Newer chart/ })).toBeVisible();
      await other.keyboard.press('Escape');
      await backToWorkbench(other).click();
      await openSection(settings(other), 'Tile sizing');
      const tile = other.getByLabel(size, { exact: true });
      await expect(tile).toHaveValue('5');
      if (withDraft) await tile.fill('7');
      await other.evaluate(() => document.dispatchEvent(new Event('release-stencil')));
      expect((await download).suggestedFilename()).toMatch(/^chart-0-stencil-01-[0-9a-f]{6}\.stl$/);

      if (withDraft) {
        const loadNewer = other.getByRole('button', { name: 'Load the newer version' });
        await expect(loadNewer).toBeVisible();
        await expect(tile).toHaveValue('7');
        await expect(page.getByLabel(size, { exact: true })).toHaveValue('6');
        await loadNewer.press('Enter');
        await expect(tile).toHaveValue('6');
        await expect(projectButton(other)).toBeFocused();
      } else {
        await expect(tile).toHaveValue('6');
        await expect(projectTitle(other, 'Newer chart')).toBeVisible();
        await saved(other);
      }
    }
  );
}

/** The Tile size saved in each browser project, by title, read from IndexedDB. */
const storedTiles = (page: Page) =>
  page.evaluate(
    () =>
      new Promise<Record<string, number>>((resolve, reject) => {
        const request = indexedDB.open('stencilator-workspace');
        request.onerror = () => {
          reject(request.error ?? new Error('The workspace database could not open.'));
        };
        request.onsuccess = () => {
          const db = request.result;
          const read = db.transaction('projects', 'readonly').objectStore('projects').getAll();
          read.onerror = () => {
            db.close();
            reject(read.error ?? new Error('The saved projects could not be read.'));
          };
          read.onsuccess = () => {
            const records = read.result as { title: string; file: Blob }[];
            Promise.all(
              records.map(async ({ title, file }) => {
                const project = JSON.parse(await file.text()) as { tiles: { tile_mm: number } };
                return [title, project.tiles.tile_mm] as const;
              })
            )
              .then((entries) => {
                resolve(Object.fromEntries(entries));
              }, reject)
              .finally(() => {
                db.close();
              });
          };
        };
      })
  );

test('a second tab cannot overwrite a newer save and can keep its draft as a copy', async ({
  page,
  context
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.addInitScript(() => {
    let held: (() => void) | undefined;
    let intercept = true;
    document.addEventListener('release-save', () => {
      held?.();
      held = undefined;
    });
    window.Worker = class extends Worker {
      override postMessage(
        message: { request?: { kind?: string } },
        options: StructuredSerializeOptions | Transferable[] = []
      ): void {
        if (message.request?.kind === 'projectFile' && intercept) {
          intercept = false;
          held = () => {
            if (Array.isArray(options)) super.postMessage(message, options);
            else super.postMessage(message, options);
          };
          document.documentElement.dataset.heldSave = 'yes';
        } else if (Array.isArray(options)) super.postMessage(message, options);
        else super.postMessage(message, options);
      }
    };
  });
  await other.goto('/');
  const size = 'Tile (mm)';
  await openSection(settings(other), 'Tile sizing');
  await other.getByLabel(size, { exact: true }).fill('7');
  await expect(other.locator('html')).toHaveAttribute('data-held-save', 'yes');
  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel(size, { exact: true }).fill('6');
  await saved(page);
  await other.evaluate(() => document.dispatchEvent(new Event('release-save')));
  await expect(other.getByRole('button', { name: 'Load the newer version' })).toBeVisible();
  await expect(other.getByLabel(size, { exact: true })).toHaveValue('7');
  await other.getByRole('button', { name: 'Keep mine as a copy' }).press('Enter');
  // The notice and its focused button have gone, so focus moves to the project.
  await expect(projectTitle(other, 'chart-0 (copy)')).toBeVisible();
  await expect(projectButton(other)).toBeFocused();
  await expect(other.getByLabel(size, { exact: true })).toHaveValue('7');
  await expect(page.getByLabel(size, { exact: true })).toHaveValue('6');
  // The stale write never reached the original record; only the copy holds the draft.
  expect(await storedTiles(page)).toEqual({ 'chart-0': 6, 'chart-0 (copy)': 7 });
});

test('a view-only save from another tab keeps Files and this tab’s undo history', async ({
  page,
  context
}) => {
  await page.addInitScript(() => {
    window.BroadcastChannel = class extends BroadcastChannel {
      constructor(name: string) {
        super(name);
        if (name !== 'stencilator-workspace') return;
        this.addEventListener('message', () => {
          const root = document.documentElement;
          root.dataset.workspaceBroadcasts = String(
            Number(root.dataset.workspaceBroadcasts ?? 0) + 1
          );
        });
      }
    };
  });
  const revision = () =>
    page.evaluate(
      () =>
        new Promise<number>((resolve, reject) => {
          const request = indexedDB.open('stencilator-workspace');
          request.onerror = () => {
            reject(request.error ?? new Error('The workspace database could not open.'));
          };
          request.onsuccess = () => {
            const db = request.result;
            const tx = db.transaction('projects', 'readonly');
            const read = tx.objectStore('projects').getAll();
            read.onsuccess = () => {
              const record = (read.result as { title: string; revision: number }[]).find(
                ({ title }) => title === 'chart-0'
              );
              if (!record) {
                db.close();
                reject(new Error('The saved project could not be read.'));
                return;
              }
              tx.oncomplete = () => {
                db.close();
                resolve(record.revision);
              };
            };
          };
        })
    );

  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await openSection(settings(page), 'Tile sizing');
  const tile = page.getByLabel('Tile (mm)', { exact: true });
  await tile.fill('6');
  await saved(page);
  await showView(page, 'Side by side');
  await saved(page);
  await exportButton(page).click();
  await expect(page.getByRole('heading', { name: 'Export', exact: true })).toBeVisible();
  const before = await revision();

  const other = await context.newPage();
  await other.goto('/');
  await expect(other.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
  // A paint choice changes only the view, so the artwork bytes stay the same.
  await artworkPaints(other);
  const paint = other.getByRole('button', { name: /^Paint 2, #/ });
  await paint.click();
  await expect(paint).toHaveAttribute('aria-pressed', 'true');
  await expect.poll(revision).toBeGreaterThan(before);
  await saved(other);

  // This tab saw the newer revision and adopted it without reopening the project.
  await expect(page.locator('html')).toHaveAttribute('data-workspace-broadcasts', '1');
  await expect(page.getByRole('heading', { name: 'Export', exact: true })).toBeVisible();

  await backToWorkbench(page).click();
  await expectView(page, 'Side by side');
  // Later view-only saves commit against the adopted revision instead of conflicting.
  const adopted = await revision();
  await showView(page, 'Chart');
  await expect.poll(revision).toBeGreaterThan(adopted);
  await saved(page);
  const adoptedAfterWrite = await revision();
  await showView(page, 'Side by side');
  await expect.poll(revision).toBeGreaterThan(adoptedAfterWrite);
  await saved(page);
  await expectView(page, 'Side by side');

  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
  await expect(undo).toBeEnabled();
  await undo.click();
  await expect(tile).toHaveValue('5');
  await saved(page);
});

test('a stale draft cannot bring a removed project back under its old name', async ({
  page,
  context
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  // A tab can miss the notification; the revision check must still stop its write.
  await other.addInitScript(() => {
    window.BroadcastChannel = class extends BroadcastChannel {
      override set onmessage(_listener: BroadcastChannel['onmessage']) {
        // Ignore messages from other tabs.
      }
    };
  });
  await other.goto('/');
  await openSection(settings(other), 'Tile sizing');
  const tile = other.getByLabel('Tile (mm)', { exact: true });
  await expect(tile).toHaveValue('5');

  await openProjectActions(page);
  await page.getByRole('button', { name: 'Remove from this browser…' }).click();
  await page.getByRole('button', { name: 'Remove project', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'What are you making?' })).toBeVisible();

  await tile.fill('7');
  await expect(
    other.getByRole('region', { name: 'This project was removed in another tab', exact: true })
  ).toBeVisible();
  await other.getByRole('button', { name: 'Keep mine as a copy' }).click();
  await saved(other);
  const picker = await projects(other, 'chart-0 (copy)');
  await expect(picker.getByRole('listitem')).toHaveCount(1);
  await expect(picker.getByRole('button', { name: /^chart-0 \(copy\)/ })).toBeVisible();
  await other.keyboard.press('Escape');
  await expect(tile).toHaveValue('7');
});

test('a rename form asks again if the name changed while it was open', async ({
  page,
  context
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.goto('/');

  await openProjectActions(page);
  await page.getByRole('button', { name: 'Rename…' }).click();
  const rename = page.getByRole('dialog', { name: 'Rename project' });
  await rename.getByRole('textbox', { name: 'Project name' }).fill('Garden draft');
  await renameProject(other, 'Garden final');
  await expect(page.locator('header').getByText('Garden final', { exact: true })).toBeVisible();
  await rename.getByRole('button', { name: 'Save name' }).click();
  await expect(rename.getByRole('alert')).toContainText('“Garden final”');
  await expect(rename.getByRole('textbox', { name: 'Project name' })).toHaveValue('Garden draft');
  await expect(projectTitle(other, 'Garden final')).toBeVisible();
  await rename.getByRole('button', { name: 'Save name' }).click();
  await saved(page);
  await expect(projectTitle(other, 'Garden draft')).toBeVisible();

  await openProjectActions(page);
  await page.getByRole('button', { name: 'Rename…' }).click();
  await rename.getByRole('textbox', { name: 'Project name' }).fill('Garden sign');
  await openSection(settings(other), 'Tile sizing');
  await other.getByLabel('Tile (mm)', { exact: true }).fill('6');
  await saved(other);
  await expect(page.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
  await rename.getByRole('button', { name: 'Save name' }).click();
  await saved(page);
  await expect(projectTitle(other, 'Garden sign')).toBeVisible();
  await expect(other.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
});

test('removal needs a new confirmation after another tab saves', async ({ page, context }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.goto('/');

  await openProjectActions(page);
  await page.getByRole('button', { name: 'Remove from this browser…' }).click();
  const dialog = page.getByRole('dialog', { name: 'Remove project' });
  const remove = dialog.getByRole('button', { name: 'Remove project', exact: true });
  const size = 'Tile (mm)';
  await openSection(settings(other), 'Tile sizing');
  await other.getByLabel(size, { exact: true }).fill('6');
  await saved(other);
  await expect(page.getByLabel(size, { exact: true })).toHaveValue('6');
  await expect(remove).toBeDisabled();
  await expect(dialog.getByRole('alert')).toContainText('Reopen this dialog to confirm');
  await dialog.getByRole('button', { name: 'Cancel' }).click();
  await page.keyboard.press('Escape');
  await other.reload();
  await expect(other.getByLabel(size, { exact: true })).toHaveValue('6');

  await openProjectActions(page);
  await page.getByRole('button', { name: 'Remove from this browser…' }).click();
  await remove.click();
  await expect(page.getByRole('heading', { name: 'What are you making?' })).toBeVisible();
});

for (const choice of ['incoming artwork', 'text'] as const) {
  test(`replacing with ${choice} needs a new confirmation after another tab saves`, async ({
    page,
    context
  }) => {
    await page.goto('/');
    await page.getByRole('button', { name: 'Free-form', exact: true }).click();
    await page.getByRole('button', { name: 'Try the badge' }).click();
    await openProjectActions(page);
    await page.getByRole('button', { name: 'Keep project' }).click();
    await page.keyboard.press('Escape');
    await saved(page);
    const other = await context.newPage();
    await other.goto('/');

    await openSection(artwork(page), 'Artwork');
    if (choice === 'text') {
      await page.getByRole('button', { name: 'Type text', exact: true }).click();
    } else {
      await page.getByLabel('Picture file', { exact: true }).setInputFiles(IMAGE);
    }
    const dialog = page.getByRole('dialog', {
      name: choice === 'text' ? 'Type text' : 'Open “chart-0”'
    });
    const replace = dialog.getByRole('button', { name: 'Replace artwork', exact: true });
    await expect(replace).toBeEnabled();

    const file = other.waitForEvent('filechooser');
    await openSection(artwork(other), 'Artwork');
    await other.getByRole('button', { name: 'Replace', exact: true }).click();
    await (
      await file
    ).setFiles({
      name: 'updated.svg',
      mimeType: 'image/svg+xml',
      buffer: Buffer.from(WIDE_SVG)
    });
    await saved(other);
    await expect(page.getByText('updated.svg', { exact: true })).toBeVisible();
    await expect(replace).toBeDisabled();
    await expect(dialog.getByRole('alert')).toContainText('The project has changed');

    if (choice === 'text') {
      await dialog.getByRole('button', { name: 'Cancel', exact: true }).click();
      await page.getByRole('button', { name: 'Type text', exact: true }).click();
      await replace.click();
      await expect(page.getByLabel('Text', { exact: true })).toHaveValue('YOUR TEXT');
    } else {
      await dialog.getByRole('button', { name: 'Start new project', exact: true }).click();
      await expect(projectTitle(page, 'chart-0')).toBeVisible();
      await expect(other.getByText('updated.svg', { exact: true })).toBeVisible();
    }
  });
}

test('a failed separate artwork import is visible alongside stale replacement', async ({
  page,
  context
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.goto('/');
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'broken.png',
    mimeType: 'image/png',
    buffer: Buffer.from('not a PNG')
  });
  const dialog = page.getByRole('dialog', { name: 'Open “broken”' });
  const replace = dialog.getByRole('button', { name: 'Replace artwork' });
  await expect(replace).toBeEnabled();
  await openSection(settings(other), 'Tile sizing');
  await other.getByLabel('Tile (mm)', { exact: true }).fill('6');
  await saved(other);
  await expect(replace).toBeDisabled();
  await expect(dialog.getByRole('alert')).toHaveCount(1);
  await dialog.getByRole('button', { name: 'Start new project' }).click();
  await expect(dialog.getByRole('alert')).toHaveCount(2);
  await expect(dialog.getByRole('alert').first()).toContainText('The project has changed');
  await expect(dialog.getByRole('alert').last()).not.toContainText('The project has changed');
  await expect(replace).toBeDisabled();
  await expect(dialog.getByRole('button', { name: 'Start new project' })).toBeEnabled();
});

test('settings and theme remembered by v0.1.0 carry over to a new workspace', async ({ page }) => {
  await page.addInitScript(() => {
    if (localStorage.getItem('stencilator.settings') === null) {
      localStorage.setItem('stencilator.settings', JSON.stringify({ tileMm: 6, sizing: 'pixels' }));
      localStorage.setItem('stencilator.theme', JSON.stringify('dark'));
    }
  });
  await page.goto('/');
  await expect(page.getByRole('button', { name: 'Pixel art', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await expect(page.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'dark');
});

test('Tile grid repairs undersized tile and canvas defaults restored for Pixel art', async ({
  page
}) => {
  await page.goto('/');
  await backups(page);
  await importBackup(
    page,
    Buffer.from(
      JSON.stringify({
        stencilator_workspace: 1,
        projects: [],
        profiles: [],
        preferences: {
          defaults: {
            sizing: 'pixels',
            tileMm: 0.1,
            dpi: 72,
            canvasWidthMm: 1,
            canvasHeightMm: 1
          },
          theme: 'auto',
          defaultProfileId: null
        }
      })
    )
  );
  const preview = page.getByRole('dialog', { name: 'Preview import' });
  await preview.getByRole('checkbox', { name: 'Also restore app preferences' }).check();
  await preview.getByRole('button', { name: 'Import backup' }).click();
  await expect(page.getByText('Workspace imported.')).toBeVisible();
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Tile grid', exact: true }).click();
  const chooser = page.waitForEvent('filechooser');
  await page.getByRole('button', { name: 'Choose artwork…' }).click();
  await (await chooser).setFiles(IMAGE);
  await expect(page.getByRole('img', { name: /^The chart, / })).toBeVisible();
  await openSection(settings(page), 'Tile sizing');
  await expect(page.getByRole('button', { name: 'Resample' })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(page.getByLabel('Tile (mm)', { exact: true })).toHaveValue('5');
});

test('starting a separate project with an incoming picture uses the workspace mode', async ({
  page
}) => {
  await page.addInitScript(() => {
    localStorage.setItem('stencilator.settings', JSON.stringify({ projectMode: 'freeform' }));
  });
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await openSection(settings(page), 'Stencil mode');
  const modes = page.getByRole('group', { name: 'Stencil mode' });
  await expect(modes.getByRole('button', { name: 'Tiles', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );

  await page.getByLabel('Picture file', { exact: true }).setInputFiles(IMAGE);
  await page.getByRole('button', { name: 'Start new project', exact: true }).click();
  await expect(modes.getByRole('button', { name: 'Free-form', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
});

test('a browser without storage keeps the draft editable and asks before leaving it', async ({
  page
}) => {
  await page.addInitScript(() => {
    indexedDB.open = () => {
      throw new DOMException('Denied', 'SecurityError');
    };
  });
  await page.goto('/');
  await openPicture(page);
  const recovery = page.getByRole('region', { name: 'Could not save in this browser' });
  await expect(recovery.getByText('Browser storage is unavailable.')).toBeVisible();
  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel('Tile (mm)', { exact: true }).fill('6');
  const file = page.waitForEvent('download');
  await recovery.getByRole('button', { name: 'Download project' }).click();
  expect((await readFile(await (await file).path())).toString()).toContain('"tile_mm": 6');

  await startNew(page);
  const confirm = page.waitForEvent('dialog').then(async (prompt) => {
    await prompt.dismiss();
    return prompt.message();
  });
  await page.getByRole('button', { name: 'Try the fox' }).click();
  expect(await confirm).toContain('Leave it without saving');
  await page.getByRole('button', { name: 'Back to project', exact: true }).click();
  await expect(page.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
});

test('replacing artwork asks before discarding a draft that could not be saved', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);

  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Keep failing every write.
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') {
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });

  await artworkPaints(page);
  await page.getByRole('button', { name: /^Paint 1, #/ }).click();
  await page
    .getByRole('button', { name: /^Merge paint 1, #/ })
    .first()
    .click();
  const merged = page.getByText('Merged', { exact: true });
  await expect(merged).toBeVisible();
  await expect(page.getByRole('region', { name: 'Could not save in this browser' })).toBeVisible();

  const choose = async () => {
    const chooser = page.waitForEvent('filechooser');
    await openSection(artwork(page), 'Picture');
    await page.getByRole('button', { name: 'Replace', exact: true }).click();
    const dialog = page.waitForEvent('dialog');
    await (await chooser).setFiles(FOX);
    return dialog;
  };
  const firstPrompt = await choose();
  expect(firstPrompt.message()).toBe(
    '“chart-0” could not be saved here. Replace its artwork anyway? Unsaved changes may be lost.'
  );
  await firstPrompt.dismiss();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('chart-0.png', { exact: true })).toBeVisible();
  await expect(merged).toBeVisible();

  const secondPrompt = await choose();
  await secondPrompt.accept();
  await openSection(artwork(page), 'Picture');
  await expect(page.getByText('fox.png', { exact: true })).toBeVisible();
  await expect(merged).toHaveCount(0);
});

test('Retry save keeps keyboard focus through failure and returns it to the project on success', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Preserve the native transaction implementation.
    const transaction = IDBDatabase.prototype.transaction;
    document.documentElement.dataset.failSave = 'yes';
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite' && document.documentElement.dataset.failSave === 'yes') {
        document.documentElement.dataset.failedSaveCount = String(
          Number(document.documentElement.dataset.failedSaveCount ?? 0) + 1
        );
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });
  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel('Tile (mm)', { exact: true }).fill('6');
  const recovery = page.getByRole('region', { name: 'Could not save in this browser' });
  const retry = recovery.getByRole('button', { name: 'Retry save' });
  await expect(retry).toBeEnabled();
  const before = Number(await page.locator('html').getAttribute('data-failed-save-count'));
  await retry.focus();
  await retry.press('Enter');
  await expect(page.locator('html')).toHaveAttribute('data-failed-save-count', String(before + 1));
  await expect(retry).toBeEnabled();
  await expect(retry).toBeFocused();
  await page.evaluate(() => delete document.documentElement.dataset.failSave);
  await retry.press('Enter');
  await saved(page);
  await expect(recovery).toHaveCount(0);
  await expect(projectButton(page)).toBeFocused();
});

test('a new view saves automatically after a view-only save fails', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored after the failed write.
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') {
        IDBDatabase.prototype.transaction = transaction;
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });

  await showView(page, 'Picture');
  await expect(page.getByRole('region', { name: 'Could not save in this browser' })).toContainText(
    'The browser ran out of storage space.'
  );
  await showView(page, 'Side by side');
  await saved(page);
  await page.reload();
  await expectView(page, 'Side by side');
});

test('an in-flight write keeps the unload warning after returning to the saved view', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await expectView(page, 'Chart');

  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Called with its original receiver.
    const put = IDBObjectStore.prototype.put;
    IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
      const request = put.call(this, value, key);
      const project = value as { view?: { view: string } } | null;
      if (this.name !== 'projects' || project?.view?.view !== 'stencil') return request;
      IDBObjectStore.prototype.put = put;
      const chartButton = [...document.querySelectorAll('button')].find(
        ({ textContent }) => textContent.trim() === 'Chart'
      );
      if (!chartButton) throw new Error('The chart view button is missing.');
      const root = document.documentElement;
      this.transaction.addEventListener('complete', () => {
        root.dataset.stencilWriteCommitted = 'yes';
      });
      chartButton.click();
      // Check the listener after the view updates, before the transaction completes.
      queueMicrotask(() => {
        root.dataset.chartSelected = chartButton.getAttribute('aria-pressed') ?? '';
        root.dataset.writeStillPending = String(root.dataset.stencilWriteCommitted !== 'yes');
        const unload = new Event('beforeunload', { cancelable: true });
        window.dispatchEvent(unload);
        root.dataset.unloadPrevented = String(unload.defaultPrevented);
      });
      return request;
    };
  });
  await showView(page, 'Print bed');
  const root = page.locator('html');
  await expect(root).toHaveAttribute('data-chart-selected', 'true');
  await expect(root).toHaveAttribute('data-write-still-pending', 'true');
  await expect(root).toHaveAttribute('data-unload-prevented', 'true');
  await expect(root).toHaveAttribute('data-stencil-write-committed', 'yes');
  await saved(page);
});

test('a failed view-only save clears its notice when the view returns to the saved one', async ({
  page
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored after the failed write.
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') {
        IDBDatabase.prototype.transaction = transaction;
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });

  await showView(page, 'Side by side');
  const recovery = page.getByRole('region', { name: 'Could not save in this browser' });
  await expect(recovery).toContainText('The browser ran out of storage space.');

  await showView(page, 'Chart');
  await expectView(page, 'Chart');
  await expect(recovery).toHaveCount(0);
  await saved(page);
});

for (const removed of [false, true]) {
  test(
    removed
      ? 'reconnecting for Retry save cannot recreate a removed project'
      : 'Retry save reconnects after the workspace database closes unexpectedly',
    async ({ page, context }) => {
      const file = await controlWorkerRequest(page, 'projectFile');
      await page.addInitScript(() => {
        const open = indexedDB.open.bind(indexedDB);
        let connection: IDBDatabase | undefined;
        indexedDB.open = (name, version) => {
          const request = open(name, version);
          request.addEventListener('success', () => {
            connection = request.result;
          });
          return request;
        };
        document.addEventListener('close-workspace', () => {
          // Close this connection without deleting the database, and deliver
          // the event that an unexpected close would send.
          connection?.close();
          connection?.dispatchEvent(new Event('close'));
        });
      });
      await page.goto('/');
      await openPicture(page);
      await saved(page);
      await file.hold();
      await openSection(settings(page), 'Tile sizing');
      const tile = page.getByLabel('Tile (mm)', { exact: true });
      await tile.fill('6');
      await file.held();
      await page.evaluate(() => document.dispatchEvent(new Event('close-workspace')));
      await file.release();
      const recovery = page.getByRole('region', { name: 'Could not save in this browser' });
      await expect(recovery).toBeVisible();

      if (removed) {
        const other = await context.newPage();
        await other.goto('/');
        await openProjectActions(other);
        await other.getByRole('button', { name: 'Remove from this browser…' }).click();
        await other.getByRole('button', { name: 'Remove project', exact: true }).click();
        await expect(other.getByRole('heading', { name: 'What are you making?' })).toBeVisible();
      }

      await recovery.getByRole('button', { name: 'Retry save' }).click();
      if (removed) {
        await expect(page.getByText('This project was removed in another tab')).toBeVisible();
        await expect(tile).toHaveValue('6');
        const picker = await projects(page, 'chart-0');
        await expect(picker.getByText('No saved projects here yet.')).toBeVisible();
      } else {
        await saved(page);
        await page.reload();
        await expect(tile).toHaveValue('6');
      }
    }
  );
}

test('the keyed badge fits turned, with the unchanged frame file when the bed gets smaller', async ({
  page
}) => {
  const build = await controlWorkerRequest(page, 'freeform');
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await settings(page).getByText('Plate & registration', { exact: true }).click();
  await page.getByRole('checkbox', { name: 'Use a keyed frame' }).check();
  await page.getByLabel('Clearance per edge (mm)').fill('0.25');
  await changeBed(page, '104', '101');
  await showView(page, 'Print bed');
  await page.getByRole('combobox', { name: 'Part on the bed' }).selectOption('frame');
  await showView(page, 'Top');
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit' });
  await expect(fit.getByText('Fits after a quarter-turn', { exact: true })).toBeVisible();
  const drawing = bench(page).getByRole('img', {
    name: /Registration frame on a 104 × 101 mm bed/
  });
  await expect(drawing).toBeVisible();
  const outline = await drawing.locator('use.on-bed').evaluate((part) => {
    const parent = part.parentNode;
    if (!(parent instanceof SVGGElement)) throw new Error('The part has no position on the bed.');
    const box = parent.getBBox();
    return { x: box.x, y: box.y, width: box.width, height: box.height };
  });
  expect(outline.width).toBeCloseTo(103.5, 3);
  expect(outline.height).toBeCloseTo(100.5, 3);
  expect(outline.x).toBeCloseTo(0.25, 3);
  expect(outline.y).toBeCloseTo(0.25, 3);
  const fitted = page.getByRole('button', { name: 'Fit part', exact: true });
  await fitted.click();
  await expect(fitted).toHaveAttribute('aria-pressed', 'true');
  await page.getByRole('application', { name: 'Print bed' }).press('+');
  await expect(fitted).toHaveAttribute('aria-pressed', 'false');
  await page.getByRole('button', { name: 'Reset view' }).click();
  await expect(fitted).toHaveAttribute('aria-pressed', 'true');

  const saveFrame = page.getByRole('button', { name: 'Save frame STL' });
  const downloadFrame = async () => {
    const file = page.waitForEvent('download');
    await saveFrame.click();
    return readFile(await (await file).path());
  };
  await exportButton(page).click();
  const original = await downloadFrame();
  await expect(
    bench(page).getByText('The 3MF opens with the parts side by side. Arrange them in your slicer.')
  ).toBeVisible();
  const printFiles = bench(page).getByRole('region', { name: 'Individual parts' });
  const oldVerdict = printFiles.getByText('Fits after a quarter-turn');
  await expect(oldVerdict).toBeVisible();
  await build.hold();
  await changeBed(page, '103.49', '101');
  await build.held();
  const exportFit = bench(page).getByRole('region', { name: 'Print-bed fit', exact: true });
  await expect(exportFit.getByText('Checking the latest parts against this bed…')).toBeVisible();
  await expect(oldVerdict).toHaveCount(0);
  await expect(saveFrame).toBeDisabled();
  await backToWorkbench(page).click();
  await expect(fit.getByText('Checking the latest parts against this bed…')).toBeVisible();
  await build.release();
  await exportButton(page).click();
  await expect(printFiles.getByText('Too large for this bed')).toBeVisible();
  expect(await downloadFrame()).toEqual(original);
  await backToWorkbench(page).click();
  await expect(fit.getByText('Too large for this bed', { exact: true })).toBeVisible();
  await expect(fit.getByText(/Turned: 0\.01 mm wider/)).toBeVisible();
});

test('the print-bed view frames an overhanging part together with the bed', async ({ page }) => {
  const build = await controlWorkerRequest(page, 'freeform');
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await settings(page).getByText('Plate & registration', { exact: true }).click();
  await page.getByRole('checkbox', { name: 'Use a keyed frame' }).check();
  await showBedTop(page);
  await page.getByRole('combobox', { name: 'Part on the bed' }).selectOption('frame');
  await expect(bench(page).locator('use.on-bed')).toBeVisible();
  await build.hold();
  await changeBed(page, '50', '200');
  await build.held();
  const drawing = bench(page).getByRole('img', {
    name: /Registration frame on a 50 × 200 mm bed/
  });
  await expect(drawing).toBeVisible();
  const overhang = drawing.locator('use.overhang');
  const surface = drawing.locator('rect.surface');

  const boundsOf = (locator: Locator) =>
    locator.evaluate((element) => {
      const svg = (element as SVGGraphicsElement).ownerSVGElement;
      const matrix = svg?.getScreenCTM();
      if (!svg || !matrix) throw new Error('The drawing has no screen matrix.');
      const point = svg.createSVGPoint();
      const box = element.getBoundingClientRect();
      const at = (x: number, y: number): [number, number] => {
        point.x = x;
        point.y = y;
        const mapped = point.matrixTransform(matrix.inverse());
        return [mapped.x, mapped.y];
      };
      const corners = [
        at(box.left, box.top),
        at(box.right, box.top),
        at(box.left, box.bottom),
        at(box.right, box.bottom)
      ];
      const xs = corners.map(([x]) => x);
      const ys = corners.map(([, y]) => y);
      return {
        left: Math.min(...xs),
        top: Math.min(...ys),
        right: Math.max(...xs),
        bottom: Math.max(...ys)
      };
    });
  const viewBox = async () => {
    const value = await drawing.getAttribute('viewBox');
    if (!value) throw new Error('The drawing has no viewBox.');
    return value.split(' ').map(Number);
  };
  const contains = (box: number[], bounds: Awaited<ReturnType<typeof boundsOf>>) => {
    const [x, y, width, height] = box;
    expect(x).toBeLessThanOrEqual(bounds.left + 0.01);
    expect(y).toBeLessThanOrEqual(bounds.top + 0.01);
    expect((x ?? 0) + (width ?? 0)).toBeGreaterThanOrEqual(bounds.right - 0.01);
    expect((y ?? 0) + (height ?? 0)).toBeGreaterThanOrEqual(bounds.bottom - 0.01);
  };

  // The retained mesh now overhangs, but its fit verdict has not been rebuilt.
  await expect(overhang).toHaveCount(0);
  const retained = await boundsOf(drawing.locator('use.on-bed'));
  expect(retained.left).toBeCloseTo(-25.25, 0);
  expect(retained.right).toBeCloseTo(75.25, 0);
  contains(await viewBox(), retained);

  await build.release();
  await expect(overhang).toBeVisible();
  const top = await boundsOf(overhang);
  expect(top.left).toBeCloseTo(-25.25, 0);
  expect(top.top).toBeCloseTo(48.25, 0);
  expect(top.right).toBeCloseTo(75.25, 0);
  expect(top.bottom).toBeCloseTo(151.75, 0);
  const topBed = await boundsOf(surface);
  const together = await viewBox();
  contains(together, top);
  contains(together, topBed);

  const fitPart = page.getByRole('button', { name: 'Fit part', exact: true });
  await fitPart.click();
  await expect(fitPart).toHaveAttribute('aria-pressed', 'true');
  const closeUp = await viewBox();
  contains(closeUp, top);
  expect(closeUp[1]).toBeGreaterThan(topBed.top);

  const fitBed = page.getByRole('button', { name: 'Fit bed', exact: true });
  await fitBed.click();
  await expect(fitBed).toHaveAttribute('aria-pressed', 'true');
  expect(await viewBox()).toEqual(together);
  await showView(page, '3D');
  const model = bench(page).getByRole('application', { name: 'Print bed' });
  await expect(model).toHaveAttribute('aria-busy', 'false');
  await expect(model.locator('canvas')).toBeVisible();
});

test('undoing the keyed frame returns to the selected plate and its tools', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await openSection(settings(page), 'Bridges');
  await settings(page).getByRole('button', { name: 'Raised', exact: true }).click();
  await showBedTop(page);
  const part = page.getByRole('combobox', { name: 'Part on the bed' });
  await part.selectOption({ label: 'Coat 1 · Plate 2 · #EF7D2D' });
  const paint = await part.inputValue();
  await saved(page);
  await addPrint(page).click();
  await bench(page).getByRole('button', { name: 'Add keyed frame' }).click();
  await part.selectOption('frame');
  await page.getByRole('button', { name: 'Undo (Ctrl+Z)', exact: true }).click();
  await expect(part).toHaveValue(paint);
  await addPrint(page).hover();
  await expect(addBridge(page)).toBeEnabled();
  await expect(bench(page).locator('svg.plate')).toBeVisible();
});

test('Fit in sizes only the artwork; Fit to bed follows changes to the rim, not its height', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await changeBed(page, '100', '100');
  await openSection(settings(page), 'Artwork size');
  const sizes = settings(page).getByRole('group', { name: 'Artwork size' });
  await sizes.getByRole('button', { name: 'Fit in', exact: true }).click();
  await settings(page).getByLabel('Width (mm)', { exact: true }).fill('70');
  await settings(page).getByLabel('Height (mm)', { exact: true }).fill('70');
  await showBedTop(page);
  const add = addPrint(page);
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit', exact: true });
  await add.hover();
  await expect(add).toHaveAttribute('aria-expanded', 'true');
  await bench(page).getByRole('button', { name: 'Add keyed frame' }).click();
  await expect(fit).toContainText('Too large for this bed');
  await expect(settings(page).getByText('Resulting size: 70 × 70 mm')).toBeVisible();
  await fit.getByRole('button', { name: 'Fit to bed' }).click();
  await expect(fit).toContainText('Fits as drawn');
  await expect(settings(page).getByText('Resulting size: 66.4 × 66.4 mm')).toBeVisible();
  await expect(fit).toContainText('97 × 100 mm · 1.8 mm tall');

  await add.press('Enter');
  const frameSettings = bench(page).getByRole('button', { name: 'Frame settings…' });
  await expect(frameSettings).toBeVisible();
  await frameSettings.press('Escape');
  await expect(add).toBeFocused();
  await expect(frameSettings).toBeHidden();
  await add.press('Enter');
  await frameSettings.press('Enter');
  await expect(
    settings(page).getByRole('button', { name: 'Plate & registration', exact: true })
  ).toBeFocused();
  await settings(page).getByLabel('Rim width (mm)').fill('8');
  await expect(settings(page).getByText('Resulting size: 60.4 × 60.4 mm')).toBeVisible();
  await expect(fit).toContainText('Fits as drawn');
  await settings(page).getByLabel('Height above plate (mm)').fill('1.1');
  await expect(fit).toContainText('97 × 100 mm · 2.3 mm tall');
  await expect(settings(page).getByText('Resulting size: 60.4 × 60.4 mm')).toBeVisible();
  await saved(page);
  await page.reload();
  await openSection(settings(page), 'Plate & registration');
  await expect(settings(page).getByLabel('Rim width (mm)')).toHaveValue('8');
  await expect(settings(page).getByLabel('Height above plate (mm)')).toHaveValue('1.1');
  await expect(fit).toContainText('97 × 100 mm · 2.3 mm tall');
});

test('a disabled keyed frame remembers its rim and flush height after reopening', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await changeBed(page, '100', '100');
  await openSection(settings(page), 'Artwork size');
  await settings(page).getByRole('button', { name: 'Fit to bed', exact: true }).click();

  await openSection(settings(page), 'Plate & registration');
  const frame = settings(page).getByLabel('Use a keyed frame');
  const rim = settings(page).getByLabel('Rim width (mm)');
  const height = settings(page).getByLabel('Height above plate (mm)');
  const result = (size: string) => settings(page).getByText(`Resulting size: ${size} mm`);
  await frame.check();
  await rim.fill('8');
  await height.fill('0');
  await expect(result('60.4 × 60.4')).toBeVisible();

  await frame.uncheck();
  await expect(result('80 × 80')).toBeVisible();
  await saved(page);
  await page.reload();
  await openSection(settings(page), 'Plate & registration');
  await expect(frame).not.toBeChecked();
  await openSection(settings(page), 'Artwork size');
  await expect(result('80 × 80')).toBeVisible();
  await frame.check();
  await expect(rim).toHaveValue('8');
  await expect(height).toHaveValue('0');
  await expect(result('60.4 × 60.4')).toBeVisible();
});

test('film gets room on the frame and a clip to print, and named marks show what will be cut', async ({
  page
}) => {
  const problems = watchForProblems(page);
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await openSection(settings(page), 'Plate & registration');
  await settings(page).getByLabel('Use a keyed frame').check();
  const rim = settings(page).getByLabel('Rim width (mm)');
  const height = settings(page).getByLabel('Height above plate (mm)');
  await expect(rim).toHaveValue('5');
  const film = settings(page).getByRole('group', { name: 'Masking film' });
  await film.getByRole('button', { name: 'Under frame' }).click();
  await expect(rim).toHaveValue('8');
  await expect(height).toHaveValue('0.6');
  const clearance = settings(page).getByLabel('Clip clearance per side (mm)');
  await expect(clearance).toHaveCount(0);
  await film.getByRole('button', { name: 'Clipped on top' }).click();
  await expect(rim).toHaveValue('10.2');
  await expect(height).toHaveValue('1.2');
  await rim.fill('8');
  await expect(page.getByText(/needs a rim at least 10\.2 mm wide/).first()).toBeVisible();
  await rim.fill('10.2');
  await expect(page.getByText(/needs a rim at least/)).toHaveCount(0);

  // The clip is a part of its own: an STL whose tongue follows the clearance, and a place on the bed.
  await expect(clearance).toHaveValue('-0.05');
  const save = async (part: string) => {
    await exportButton(page).click();
    const download = page.waitForEvent('download');
    await page.getByRole('button', { name: `Save ${part} STL` }).click();
    const file = await readFile(await (await download).path());
    await backToWorkbench(page).click();
    return file;
  };
  const [frame, tight] = [await save('frame'), await save('clip')];
  await clearance.fill('0.1');
  expect(await save('clip')).not.toEqual(tight);
  expect(await save('frame')).toEqual(frame);
  await showView(page, 'Print bed');
  const part = page.getByRole('combobox', { name: 'Part on the bed' });
  await part.selectOption('clip');
  await expect(page.getByText(/111 × 114 mm · 2\.6 mm tall/)).toBeVisible();

  await openSection(settings(page), 'Detail & finishing');
  await settings(page).getByLabel('Add the colour’s name').check();
  await artworkPaints(page);
  // The name is read out as well as shown.
  await expect(page.getByRole('button', { name: /^Paint 1, #1D2F5C, Navy,/ })).toContainText(
    'Navy'
  );
  await page.getByRole('button', { name: 'RAL Classic', exact: true }).click();
  await expect(page.getByRole('button', { name: /^Paint 1, #1D2F5C, RAL \d{4} / })).toContainText(
    /RAL \d{4} [A-Z][a-z ]+ \(approx\.\)/
  );
  // Long names and the buttons keep to the panel instead of being cut off.
  const tooWide = await page
    .locator('.panel section')
    .evaluateAll((sections) =>
      sections
        .filter((section) => section.scrollWidth > section.clientWidth)
        .map((section) => section.querySelector('h2, h3')?.textContent.trim())
    );
  expect(tooWide).toEqual([]);

  await saved(page);
  await page.reload();
  await expect(part).toHaveValue('clip');
  await openSection(settings(page), 'Plate & registration');
  await expect(clearance).toHaveValue('0.1');
  await film.getByRole('button', { name: 'None' }).click();
  // The clip has gone from the bed, and the frame keeps its size.
  await expect(part.locator('option[value="clip"]')).toHaveCount(0);
  await expect(rim).toHaveValue('10.2');
  expect((await save('frame')).byteLength).toBeLessThan(frame.byteLength);
  expect(problems).toEqual([]);
});

test('a clip picked while it is being removed does not come back later', async ({ page }) => {
  const build = await controlWorkerRequest(page, 'freeform');
  await page.goto('/');
  await page.getByRole('button', { name: 'Free-form', exact: true }).click();
  await page.getByRole('button', { name: 'Try the badge' }).click();
  await openSection(settings(page), 'Plate & registration');
  await settings(page).getByLabel('Use a keyed frame').check();
  const film = settings(page).getByRole('group', { name: 'Masking film' });
  await film.getByRole('button', { name: 'Clipped on top' }).click();
  await showView(page, 'Print bed');
  const part = page.getByRole('combobox', { name: 'Part on the bed' });
  const clip = part.locator('option[value="clip"]');
  await expect(clip).toHaveCount(1);
  const plate = await part.inputValue();

  // The list still shows the last build's parts while the next one is made.
  await build.hold();
  await film.getByRole('button', { name: 'None' }).click();
  await build.held();
  await part.selectOption('clip');
  await build.release();
  await expect(clip).toHaveCount(0);
  await expect(part).toHaveValue(plate);
  await film.getByRole('button', { name: 'Clipped on top' }).click();
  await expect(clip).toHaveCount(1);
  await expect(part).toHaveValue(plate);
});

test('the print bed retains the fit verdict while Tiles thickness is invalid', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await settings(page).getByText('Stencils', { exact: true }).click();
  const thickness = settings(page).getByLabel('Thickness (mm)');
  await thickness.fill('0.1');
  await showView(page, 'Print bed');

  const verdict = bench(page).getByText('Fits as drawn', { exact: true });
  const drawing = bench(page).getByRole('img', { name: /on a .* mm bed/ });
  const guidance = bench(page).getByText(
    'Set Thickness between 0.2 and 20 mm to see the footprint.'
  );
  await expect(verdict).toBeVisible();
  await expect(guidance).toBeVisible();
  await expect(drawing).toHaveCount(0);

  await thickness.fill('0.2');
  await showView(page, 'Top');
  await expect(drawing).toBeVisible();
  await expect(guidance).toHaveCount(0);
  await expect(verdict).toBeVisible();
  await saved(page);
});

test('the bed viewport ignores horizontal-only wheel movement', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await showBedTop(page);
  const viewport = page.getByRole('application', { name: 'Print bed' });
  const scene = viewport.locator('.scene');
  const scale = async (): Promise<number> => {
    const transform = await scene.evaluate((element) => element.style.transform);
    const value = /scale\(([^)]+)\)/.exec(transform)?.[1];
    return Number(value ?? 1);
  };

  await viewport.dispatchEvent('wheel', { deltaX: 120, deltaY: 0 });
  expect(await scale()).toBe(1);
  await viewport.dispatchEvent('wheel', { deltaX: 0, deltaY: -100 });
  await expect.poll(scale).toBeCloseTo(1.22, 5);
  await viewport.dispatchEvent('wheel', { deltaX: 0, deltaY: 100 });
  await expect.poll(scale).toBeCloseTo(1, 5);
});

test('Tiles checks the saved bed in the preview and in Files', async ({ page }) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Pixel art', exact: true }).click();
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await choosePerPixel(page);
  await page.getByLabel('Tile (mm)', { exact: true }).fill('20');
  await changeBed(page, '500', '500');
  await saved(page);
  await page.reload();
  await showBedTop(page);
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit' });
  await expect(fit.getByText('Fits as drawn', { exact: true })).toBeVisible();
  await expect(bench(page).getByRole('img', { name: /on a 500 × 500 mm bed/ })).toBeVisible();
  await exportButton(page).click();
  await expect(fit.getByText('All parts fit as drawn.', { exact: true })).toBeVisible();
  await changeBed(page, '50', '50');
  await expect(fit.getByText(/Too large for this bed/).first()).toBeVisible();
  await fit.getByRole('button', { name: 'Change size…' }).click();
  await expect(
    settings(page).getByRole('button', { name: 'Tile sizing', exact: true })
  ).toBeFocused();
});

test('tile stencils get a margin with a number, a keyed frame and film grooves', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the fox' }).click();
  await showBedTop(page);
  const panel = settings(page);
  const parts = bench(page).getByRole('combobox').first().locator('option');
  const plain = await parts.count();

  // From the bed, a frame brings the margin it needs.
  await bench(page).getByRole('button', { name: 'Add to print' }).click();
  await bench(page).getByRole('button', { name: 'Add keyed frame' }).click();
  await openSection(panel, 'Stencils');
  const margin = panel.getByRole('checkbox', { name: 'Solid margin round the grid' });
  await expect(margin).toBeChecked();
  await expect(panel.getByRole('checkbox', { name: 'Use a keyed frame' })).toBeChecked();
  await expect(parts).toHaveCount(plain + 1);
  await panel.getByRole('button', { name: 'Clipped on top', exact: true }).click();
  await expect(panel.getByLabel('Rim width (mm)', { exact: true })).toHaveValue('10.2');
  await expect(parts).toHaveCount(plain + 2);
  await expect(panel.getByText(/^Each stencil: 2\d\d/)).toBeVisible();
  // The tiles made room, so everything still fits the bed.
  await expect(
    bench(page)
      .getByRole('region', { name: 'Print-bed fit' })
      .getByText('Fits as drawn', { exact: true })
  ).toBeVisible();

  await saved(page);
  await exportButton(page).click();
  await expect(page.getByRole('button', { name: 'Save frame STL' })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Save clip STL' })).toBeVisible();
  await expect(page.getByText('The zip has the frame and film clip too.')).toBeVisible();
  const zip = page.getByRole('button', { name: 'Save all stencils' });
  expect(await zipEntries(page, () => zip.click())).toBe(plain + 2);

  // It is all kept with the project, and goes again with the margin.
  await page.reload();
  await openSection(panel, 'Stencils');
  await expect(margin).toBeChecked();
  await margin.uncheck();
  await expect(panel.getByRole('checkbox', { name: 'Use a keyed frame' })).toHaveCount(0);
  await exportButton(page).click();
  await expect(page.getByRole('button', { name: 'Save all stencils' })).toBeEnabled();
  await expect(page.getByRole('button', { name: 'Save frame STL' })).toHaveCount(0);
  expect(await zipEntries(page, () => zip.click())).toBe(plain);
});

test('a tile frame shows on the thickest plate, and the next picture keeps its clip fit', async ({
  page
}) => {
  await page.goto('/');
  await page.getByRole('button', { name: 'Try the fox' }).click();
  const panel = settings(page);
  const margin = panel.getByRole('checkbox', { name: 'Solid margin round the grid' });
  const clearance = panel.getByLabel('Clip clearance per side (mm)');
  const addClip = async () => {
    await openSection(panel, 'Stencils');
    await margin.check();
    await panel.getByRole('checkbox', { name: 'Use a keyed frame' }).check();
    await panel.getByRole('button', { name: 'Clipped on top', exact: true }).click();
  };
  await addClip();
  await expect(clearance).toHaveValue('-0.05');
  await clearance.fill('0.1');

  // The frame stands above a 20 mm plate, which is as thick as plates go.
  await panel.getByLabel('Thickness (mm)').fill('20');
  await showBedTop(page);
  await bench(page).getByRole('combobox', { name: 'Part on the bed' }).selectOption('frame');
  await expect(bench(page).getByText(/· 21\.2 mm tall/)).toBeVisible();
  await expect(bench(page).getByText(/^Set Thickness between/)).toHaveCount(0);

  await page.getByLabel('Picture file', { exact: true }).setInputFiles(RESAMPLED_FOX);
  await page
    .getByRole('dialog', { name: 'Open “fox-resampled”' })
    .getByRole('button', { name: 'Replace artwork', exact: true })
    .click();
  await openSection(panel, 'Stencils');
  await expect(margin).not.toBeChecked();
  await addClip();
  await expect(clearance).toHaveValue('0.1');
});

test('a Tiles recovery download uses the committed bed after a later save fails', async ({
  page
}) => {
  await page.goto('/');
  await openFittedPicture(page);
  await saved(page);
  await changeBed(page, '120', '345');
  await saved(page);

  // Let the worker write a newer design, then fail its IndexedDB transaction.
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored after the failed write.
    const transaction = IDBDatabase.prototype.transaction;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') {
        IDBDatabase.prototype.transaction = transaction;
        throw new DOMException('The workspace is full.', 'QuotaExceededError');
      }
      return transaction.call(this, stores, mode, options);
    };
  });
  await changeBed(page, '130', '355');
  const failed = page.getByRole('region', { name: 'Could not save in this browser' });
  await expect(failed).toContainText('The browser ran out of storage space.');
  const printer = await openPrinter(page);
  await printer.getByLabel('Bed width (mm)').fill('40');
  await printer.getByLabel('Bed depth (mm)').fill('256');
  // Bypass browser validation here to exercise production's invalid-draft recovery.
  await printer
    .locator('form')
    .evaluate((form) =>
      form.dispatchEvent(new SubmitEvent('submit', { bubbles: true, cancelable: true }))
    );
  await expectPrinter(page, '40 × 256 mm');
  // A later valid edit must reach the download, so it is not just the last saved file.
  await choosePerPixel(page);
  await page.getByLabel('Tile (mm)', { exact: true }).fill('7');
  const file = await downloadProject(page);
  const document = JSON.parse(await readFile(await file.path(), 'utf8')) as {
    tiles: { tile_mm: number };
    stencils: { bed_mm: number[] };
  };
  expect(document.tiles.tile_mm).toBe(7);
  expect(document.stencils.bed_mm).toEqual([120, 345]);
});

test('Tiles repairs an invalid legacy bed before it seeds a new project', async ({ page }) => {
  await page.addInitScript(() => {
    localStorage.setItem(
      'stencilator.settings',
      JSON.stringify({ bedWidthMm: 40, cellMm: 3, tileMm: 6, sizing: 'pixels' })
    );
  });
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  await openSection(settings(page), 'Tile sizing');
  const tile = page.getByLabel('Tile (mm)', { exact: true });
  await expect(tile).toHaveValue('6');
  await showView(page, 'Print bed');
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit' });
  const outsideRange = 'Set both bed dimensions between 50 and 2,000 mm to check fit.';
  await expect(fit.getByText(outsideRange)).toHaveCount(0);
  await expect(bench(page).getByText('256 × 256 mm', { exact: true })).toBeVisible();

  await page.reload();
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
  await expect(tile).toHaveValue('6');
  await saved(page);
});

test('the separate fit verdict does not sit beside a no-warnings message', async ({ page }) => {
  await page.goto('/');
  await workspaceReady(page);
  await page.getByLabel('Picture file', { exact: true }).setInputFiles({
    name: 'wide.svg',
    mimeType: 'image/svg+xml',
    buffer: Buffer.from(WIDE_SVG)
  });
  const noWarnings = 'No printability warnings.';
  await artworkPaints(page);
  await expect(page.getByText(noWarnings, { exact: true })).toBeVisible();
  await changeBed(page, '50', '50');
  await showView(page, 'Print bed');
  const fit = bench(page).getByRole('region', { name: 'Print-bed fit' });
  await expect(fit.getByText('Too large for this bed', { exact: true })).toBeVisible();
  await expect(bench(page).getByText(noWarnings, { exact: true })).toHaveCount(0);

  await exportButton(page).click();
  await expect(fit.getByText(/Too large for this bed/)).toBeVisible();
  await expect(bench(page).getByText(noWarnings, { exact: true })).toHaveCount(0);
});

test('zero optional printer measurements name the invalid field and allow blank or small values', async ({
  page
}) => {
  await page.goto('/');
  await managePrinters(page);
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await profiles.getByRole('textbox', { name: 'Profile name' }).fill('Fine printer');
  await profiles.getByText('Optional slicer settings', { exact: true }).click();
  const labels = ['Extrusion line width (mm)', 'Layer height (mm)', 'Nozzle diameter (mm)'];
  for (const label of labels) {
    await profiles.getByLabel(label).fill('0');
    await profiles.getByRole('button', { name: 'Save profile' }).click();
    await expect(profiles.getByRole('alert')).toContainText(label);
    await expect(profiles.getByRole('option', { name: 'Fine printer' })).toHaveCount(0);
    await profiles.getByLabel(label).fill('');
  }
  await profiles.getByLabel('Nozzle diameter (mm)').fill('0.005');
  await profiles.getByRole('button', { name: 'Save profile' }).click();
  await expect(profiles.getByRole('option', { name: 'Fine printer' })).toBeAttached();
  await expect(profiles.getByRole('alert')).toHaveCount(0);

  await page.reload();
  await managePrinters(page);
  await profiles.getByRole('combobox', { name: 'Saved profiles' }).selectOption({
    label: 'Fine printer'
  });
  await profiles.getByText('Optional slicer settings', { exact: true }).click();
  await expect(profiles.getByLabel('Nozzle diameter (mm)')).toHaveValue('0.005');
  await expect(profiles.getByLabel('Extrusion line width (mm)')).toHaveValue('');
  await expect(profiles.getByLabel('Layer height (mm)')).toHaveValue('');
});

test('printer setup cannot apply a bed while remote artwork is reopening', async ({
  page,
  context
}) => {
  const opening = await controlWorkerRequest(page, 'open');
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.goto('/');
  const printer = await openPrinter(page);
  await printer.getByLabel('Bed width (mm)').fill('210');
  await printer.getByLabel('Bed depth (mm)').fill('220');
  await opening.hold();
  await openSection(settings(other), 'Tile sizing');
  await other.getByLabel('Tile (mm)', { exact: true }).fill('6');
  await saved(other);
  await opening.held();
  const apply = printer.getByRole('button', { name: 'Apply to project' });
  await expect(apply).toBeDisabled();
  await printer
    .locator('form')
    .evaluate((form) =>
      form.dispatchEvent(new SubmitEvent('submit', { bubbles: true, cancelable: true }))
    );
  await expect(printer).toBeVisible();
  await expect(printer.getByText('256 × 256 mm', { exact: true })).toBeVisible();
  await opening.release();
  await expect(apply).toBeEnabled();
  await apply.click();
  await saved(page);
  await expect(printer).toHaveCount(0);
  await showBedTop(page);
  await expect(bench(page).getByRole('img', { name: /on a 210 × 220 mm bed/ })).toBeVisible();
});

test('compact header follows the visual order with keyboard Tab', async ({ page }) => {
  await page.setViewportSize({ width: 720, height: 900 });
  await page.goto('/');
  await openFittedPicture(page);
  await saved(page);
  const first = projectButton(page);
  const controls = [
    first,
    printerButton(page),
    exportButton(page),
    page.getByRole('button', { name: 'Theme', exact: true })
  ];
  await first.focus();
  let rowY: number | undefined;
  let lastX = 0;
  for (const control of controls) {
    await expect(control).toBeFocused();
    const box = await control.boundingBox();
    if (!box) throw new Error('Header control has no box.');
    const centreX = box.x + box.width / 2;
    const centreY = box.y + box.height / 2;
    if (rowY === undefined || Math.abs(centreY - rowY) > 5) {
      if (rowY !== undefined) expect(centreY).toBeGreaterThanOrEqual(rowY - 5);
      rowY = centreY;
      lastX = Number.NEGATIVE_INFINITY;
    }
    expect(centreX).toBeGreaterThan(lastX);
    lastX = centreX;
    await page.keyboard.press('Tab');
  }
});

test('a printer profile can be renamed without changing small restored measurements', async ({
  page
}) => {
  await page.goto('/');
  await backups(page);
  await importBackup(
    page,
    Buffer.from(
      JSON.stringify({
        stencilator_workspace: 1,
        projects: [],
        profiles: [
          {
            id: 'printer',
            revision: 1,
            name: 'Printer',
            widthMm: 200,
            depthMm: 200,
            lineWidthMm: 0.0005,
            layerHeightMm: 0.005,
            nozzleMm: 0.009
          }
        ],
        preferences: { defaults: {}, theme: 'auto', defaultProfileId: null }
      })
    )
  );
  const preview = page.getByRole('dialog', { name: 'Preview import' });
  await preview.getByRole('button', { name: 'Import backup' }).click();
  await expect(page.getByText('Workspace imported.')).toBeVisible();
  await page.keyboard.press('Escape');

  await managePrinters(page);
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await profiles.getByRole('textbox', { name: 'Profile name' }).fill('Fine settings');
  await profiles.getByRole('button', { name: 'Save profile' }).click();
  await expect(profiles.getByRole('option', { name: 'Fine settings' })).toBeAttached();

  await page.reload();
  await managePrinters(page);
  await profiles.getByRole('combobox', { name: 'Saved profiles' }).selectOption({
    label: 'Fine settings'
  });
  await profiles.getByText('Optional slicer settings', { exact: true }).click();
  await expect(profiles.getByLabel('Extrusion line width (mm)')).toHaveValue('0.0005');
  await expect(profiles.getByLabel('Layer height (mm)')).toHaveValue('0.005');
  await expect(profiles.getByLabel('Nozzle diameter (mm)')).toHaveValue('0.009');
});

test('printer profiles keep an applied bed until explicitly updated, and backups round-trip', async ({
  page,
  browser
}) => {
  await page.goto('/');
  await openPicture(page);
  await renameProject(page, 'Garden sign');
  await managePrinters(page);
  const profiles = page.getByRole('dialog', { name: 'Printer profiles' });
  await profiles.getByRole('textbox', { name: 'Profile name' }).fill('MK4 · textured sheet');
  await profiles.getByLabel('Bed width (mm)').fill('220');
  await profiles.getByLabel('Bed depth (mm)').fill('210');
  const slicerSizes = [
    ['Extrusion line width (mm)', '0.42'],
    ['Layer height (mm)', '0.2'],
    ['Nozzle diameter (mm)', '0.4']
  ] as const;
  await profiles.getByText('Optional slicer settings', { exact: true }).click();
  for (const [label, value] of slicerSizes) await profiles.getByLabel(label).fill(value);
  await profiles.getByRole('button', { name: 'Save profile' }).click();
  const printer = page.getByRole('dialog', { name: 'Printer setup' });
  await printer.getByRole('button', { name: 'Apply to project' }).click();
  await saved(page);
  await managePrinters(page);
  await profiles.getByLabel('Bed width (mm)').fill('230');
  await profiles.getByText('Optional slicer settings', { exact: true }).click();
  for (const [label, value] of slicerSizes) {
    const field = profiles.getByLabel(label);
    await expect(field).toHaveValue(value);
    await field.fill('');
  }
  await profiles.getByRole('button', { name: 'Save profile' }).click();
  await expect(printer.getByText(/uses 220 × 210 mm.*now uses 230 × 210 mm/)).toBeVisible();
  await printer.getByRole('button', { name: 'Apply update' }).click();
  await expectPrinter(page, '230 × 210 mm');

  const design = await downloadProject(page);
  const expected = await readFile(await design.path());
  await pickTheme(page, 'Dark');
  await saved(page);
  const backup = await backups(page, 'Garden sign');
  const file = page.waitForEvent('download');
  await backup.getByRole('button', { name: 'Download backup', exact: true }).click();
  const backupBytes = await readFile(await (await file).path());

  const fresh = await browser.newPage();
  try {
    await fresh.goto(page.url());
    await backups(fresh);
    await importBackup(fresh, Buffer.from('{"stencilator_workspace":1,"projects":[{}]}'));
    await expect(fresh.getByRole('dialog').getByRole('alert')).toContainText(
      'No changes were made.'
    );
    await importBackup(fresh, Buffer.from('{"stencilator_workspace":2}'));
    await expect(fresh.getByRole('dialog').getByRole('alert')).toContainText(
      'a format this version cannot read'
    );
    await importBackup(fresh, backupBytes);
    const preview = fresh.getByRole('dialog', { name: 'Preview import' });
    await expect(preview.getByRole('heading', { name: 'Preview import' })).toBeFocused();
    await expect(preview.getByText('Garden sign', { exact: true })).toBeVisible();
    await expect(preview.getByText('230 × 210 mm', { exact: true })).toBeVisible();
    const preferences = preview.getByRole('checkbox', { name: 'Also restore app preferences' });
    await expect(preferences).not.toBeChecked();
    // Abort after the first queued write while the restore's preferences read is pending.
    // The read reports AbortError, but the transaction owns the quota error.
    await fresh.evaluate(() => {
      // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored below and otherwise called with the store as `this`.
      const put = IDBObjectStore.prototype.put;
      IDBObjectStore.prototype.put = function (value: unknown, key?: IDBValidKey) {
        const request = put.call(this, value, key);
        const tx = this.transaction;
        if (
          this.name === 'projects' &&
          tx.objectStoreNames.contains('workspace') &&
          tx.objectStoreNames.contains('profiles')
        ) {
          IDBObjectStore.prototype.put = put;
          request.addEventListener('success', () => {
            Object.defineProperty(tx, 'error', {
              value: new DOMException('The workspace is full.', 'QuotaExceededError')
            });
            tx.abort();
          });
        }
        return request;
      };
    });
    const importButton = preview.getByRole('button', { name: 'Import backup' });
    await preferences.check();
    await importButton.click();
    await expect(preview.getByRole('alert')).toContainText('ran out of storage space');
    await expect(fresh.locator('html')).toHaveAttribute('data-theme', 'auto');
    await preview.getByRole('button', { name: 'Back to backup options' }).click();
    await importBackup(fresh, backupBytes);
    await expect(preview.getByText('Add', { exact: true })).toHaveCount(2);
    await expect(preferences).not.toBeChecked();
    await importButton.click();
    await expect(fresh.locator('html')).toHaveAttribute('data-theme', 'auto');
    await expect(fresh.getByText('Workspace imported.')).toBeVisible();
    await importBackup(fresh, backupBytes);
    await expect(preview.getByText('Skip: already here', { exact: true })).toHaveCount(2);
    await preferences.check();
    await preview.getByRole('button', { name: 'Import backup' }).click();
    await expect(fresh.locator('html')).toHaveAttribute('data-theme', 'dark');
    await fresh.keyboard.press('Escape');
    await (await projects(fresh)).getByRole('button', { name: /^Garden sign/ }).click();
    await expectPrinter(fresh, '230 × 210 mm', 'MK4 · textured sheet');
    expect(await readFile(await (await downloadProject(fresh)).path())).toEqual(expected);

    await managePrinters(fresh);
    const restoredProfiles = fresh.getByRole('dialog', { name: 'Printer profiles' });
    await restoredProfiles.getByText('Optional slicer settings', { exact: true }).click();
    for (const [label] of slicerSizes)
      await expect(restoredProfiles.getByLabel(label)).toHaveValue('');
    fresh.once('dialog', (prompt) => void prompt.accept());
    await restoredProfiles.getByRole('button', { name: 'Remove profile…', exact: true }).click();
    const savedProfiles = restoredProfiles.getByRole('combobox', { name: 'Saved profiles' });
    await expect(savedProfiles.locator('option')).toHaveCount(1);
    await restoredProfiles.getByRole('button', { name: 'Close', exact: true }).click();
    await fresh.reload();
    await expectPrinter(fresh, '230 × 210 mm', 'Custom bed');
  } finally {
    await fresh.close();
  }
});

test('a printer removed in another tab leaves Undo and the applied bed intact', async ({
  page,
  context
}) => {
  await page.goto('/');
  await restorePrinterProfiles(page, ['Standard sheet', 'Textured sheet'], [200, 210]);
  await openPicture(page);
  await saved(page);
  await applyPrinter(page, 'Standard sheet');
  await applyPrinter(page, 'Textured sheet');

  const other = await context.newPage();
  await other.goto('/');
  await removePrinter(other, 'Textured sheet');
  await expectPrinter(page, '200 × 210 mm', 'Custom bed');
  await saved(page);

  await page.getByRole('button', { name: 'Undo (Ctrl+Z)' }).click();
  await expectPrinter(page, '200 × 210 mm', 'Standard sheet');
  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' }).click();
  await expectPrinter(page, '200 × 210 mm', 'Custom bed');
  await saved(page);
});

for (const revised of [false, true]) {
  test(`reopening an inactive project after unlinking its printer ${revised ? 'uses a newer design' : 'keeps Undo and Redo'}`, async ({
    page,
    context
  }) => {
    await page.goto('/');
    await restorePrinterProfiles(page, ['Printer A'], [200, 210]);
    await openPicture(page);
    await saved(page);
    await renameProject(page, 'First project');
    await applyPrinter(page, 'Printer A');

    await openSection(settings(page), 'Tile sizing');
    const tile = page.getByLabel('Tile (mm)', { exact: true });
    for (const value of ['6', '7']) {
      await tile.fill(value);
      await saved(page);
    }
    const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
    const redo = page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' });
    await undo.click();
    await expect(tile).toHaveValue('6');
    await expect(redo).toBeEnabled();
    await saved(page);

    await startNew(page);
    await openPicture(page);
    await renameProject(page, 'Second project');

    if (revised) {
      const other = await context.newPage();
      await other.goto('/');
      await (
        await projects(other, 'Second project')
      )
        .getByRole('button', { name: /^First project/ })
        .click();
      await openSection(settings(other), 'Tile sizing');
      await other.getByLabel('Tile (mm)', { exact: true }).fill('8');
      await saved(other);
      await removePrinter(other, 'Printer A');
    } else {
      await removePrinter(page, 'Printer A');
    }
    await (
      await projects(page, 'Second project')
    )
      .getByRole('button', { name: /^First project/ })
      .click();
    await expectPrinter(page, '200 × 210 mm', 'Custom bed');
    if (revised) {
      await expect(tile).toHaveValue('8');
      await expect(undo).toBeDisabled();
      await expect(redo).toBeDisabled();
    } else {
      await expect(tile).toHaveValue('6');
      await expect(undo).toBeEnabled();
      await redo.click();
      await expect(tile).toHaveValue('7');
      await undo.click();
      await expect(tile).toHaveValue('6');
      await undo.click();
      await expect(tile).toHaveValue('5');
    }
  });
}

test('Undo skips a deleted printer whose bed is already custom', async ({ page, context }) => {
  const write = await controlWorkerRequest(page, 'projectFile');
  await page.goto('/');
  await restorePrinterProfiles(page, ['Printer A', 'Printer B'], [256, 256]);
  await openFittedPicture(page);
  await saved(page);
  await applyPrinter(page, 'Printer A');
  await applyPrinter(page, 'Printer B');

  const other = await context.newPage();
  await other.goto('/');
  await removePrinter(other, 'Printer A');
  const setup = await openPrinter(page);
  await expect(setup.getByRole('option', { name: 'Printer A' })).toHaveCount(0);
  await page.keyboard.press('Escape');

  await write.hold();
  const undo = page.getByRole('button', { name: 'Undo (Ctrl+Z)' });
  await undo.click();
  await write.held();
  await expectPrinter(page, '256 × 256 mm', 'Custom bed');
  // The obsolete step is already gone while the resulting draft cannot reach storage.
  await expect(undo).toBeDisabled();
  await write.release();
  await saved(page);
  await page.getByRole('button', { name: 'Redo (Ctrl+Shift+Z)' }).click();
  await expectPrinter(page, '256 × 256 mm', 'Printer B');
});

/** A workspace backup holding one printer profile, named after its id. */
const printerBackup = (id: string) =>
  Buffer.from(
    JSON.stringify({
      stencilator_workspace: 1,
      projects: [],
      profiles: [{ id, name: id, revision: 1, widthMm: 220, depthMm: 220 }],
      preferences: { defaults: {}, theme: 'auto', defaultProfileId: null }
    })
  );

test('skipping an already restored backup leaves another tab’s restore preview valid', async ({
  page,
  context
}) => {
  await page.addInitScript(() => {
    window.BroadcastChannel = class extends BroadcastChannel {
      override postMessage(message: unknown): void {
        if (this.name === 'stencilator-workspace')
          document.documentElement.dataset.workspaceBroadcast = 'yes';
        super.postMessage(message);
      }
    };
  });
  await page.goto('/');
  const options = await backups(page);
  const first = printerBackup('Textured sheet');
  await importBackup(page, first);
  const preview = page.getByRole('dialog', { name: 'Preview import' });
  const restore = preview.getByRole('button', { name: 'Import backup' });
  await restore.click();
  await expect(options.getByText('Workspace imported.')).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-workspace-broadcast', 'yes');

  const other = await context.newPage();
  await other.goto('/');
  const otherOptions = await backups(other);
  await importBackup(other, printerBackup('Smooth sheet'));
  const otherPreview = other.getByRole('dialog', { name: 'Preview import' });
  await expect(otherPreview.getByText('Add', { exact: true })).toBeVisible();

  await importBackup(page, first);
  await expect(preview.getByText('Skip: already here', { exact: true })).toBeVisible();
  await expect(
    preview.getByRole('checkbox', { name: 'Also restore app preferences' })
  ).not.toBeChecked();
  await page.evaluate(() => {
    document.documentElement.removeAttribute('data-workspace-broadcast');
  });
  await restore.click();
  await expect(options.getByText('Workspace imported.')).toBeVisible();
  expect.soft(await page.locator('html').getAttribute('data-workspace-broadcast')).toBeNull();

  await otherPreview.getByRole('button', { name: 'Import backup' }).click();
  await expect(otherOptions.getByText('Workspace imported.')).toBeVisible();
  await expect(otherOptions.getByText('0 projects · 2 printer profiles')).toBeVisible();
});

test('a restore preview that cannot be rebuilt after another tab’s import must be chosen again', async ({
  page,
  context
}) => {
  await page.goto('/');
  const options = await backups(page);
  await importBackup(page, printerBackup('Smooth sheet'));
  const preview = page.getByRole('dialog', { name: 'Preview import' });
  await expect(preview.getByText('Add', { exact: true })).toBeVisible();

  const other = await context.newPage();
  await other.goto('/');
  const otherOptions = await backups(other);
  await importBackup(other, printerBackup('Textured sheet'));
  await other
    .getByRole('dialog', { name: 'Preview import' })
    .getByRole('button', { name: 'Import backup' })
    .click();
  await expect(otherOptions.getByText('Workspace imported.')).toBeVisible();

  // The store refuses the out-of-date plan; every read after that write attempt fails.
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Still used for the write.
    const transaction = IDBDatabase.prototype.transaction;
    let wrote = false;
    IDBDatabase.prototype.transaction = function (stores, mode, options) {
      if (mode === 'readwrite') wrote = true;
      else if (wrote)
        throw new DOMException('The workspace could not be read.', 'InvalidStateError');
      return transaction.call(this, stores, mode, options);
    };
  });
  await preview.getByRole('button', { name: 'Import backup' }).click();
  await expect(options.getByRole('alert')).toHaveText('Browser storage is unavailable.');
  await expect(preview).toHaveCount(0);
  await expect(options.getByRole('button', { name: 'Import backup' })).toHaveCount(0);
});

test('text and drawings marked Tiles that cannot tile build in Free-form and keep their bytes', async ({
  page,
  browser
}) => {
  await page.addInitScript(() => {
    const create = URL.createObjectURL.bind(URL);
    URL.createObjectURL = (blob) => {
      if (blob instanceof Blob) document.documentElement.dataset.blobType = blob.type;
      return create(blob);
    };
  });
  await page.goto('/');
  await workspaceReady(page);
  const originals = [
    {
      title: 'Letter',
      source: { kind: 'text', text: 'O', font_mm: 30, colour: '#1d2f5c' }
    },
    {
      title: 'Drawing',
      source: { kind: 'svg', name: 'round.svg', data: Buffer.from(ROUND_SVG).toString('base64') }
    }
  ].map(({ title, source }) => ({
    title,
    bytes: Buffer.from(JSON.stringify({ stencilator: 1, mode: 'tiles', source }))
  }));
  for (const { title, bytes } of originals) {
    await page.getByLabel('Stencilator project file').setInputFiles({
      name: `${title}.stencilator`,
      mimeType: '',
      buffer: bytes
    });
    await expect(projectTitle(page, title)).toBeVisible();
    await saved(page);
    await exportButton(page).click();
    await expect(page.getByRole('button', { name: 'Save 3MF' })).toBeEnabled();
    const design = await downloadProject(page);
    expect(await readFile(await design.path())).toEqual(bytes);
    await expect.soft(page.locator('html')).toHaveAttribute('data-blob-type', 'application/json');
  }

  const download = page.waitForEvent('download');
  await (await backups(page, 'Drawing')).getByRole('button', { name: 'Download backup' }).click();
  const backupBytes = await readFile(await (await download).path());
  const fresh = await browser.newPage();
  try {
    await fresh.goto(page.url());
    const dialog = await backups(fresh);
    const font = '**/NotoSans-Bold-*.ttf';
    await fresh.route(font, (route) => route.fulfill({ status: 503 }));
    await importBackup(fresh, backupBytes);
    await expect(dialog.getByRole('alert')).toContainText('Could not check the projects');
    await expect(dialog.getByRole('button', { name: 'Choose backup…' })).toBeEnabled();
    await fresh.unroute(font);
    await importBackup(fresh, backupBytes);
    const preview = fresh.getByRole('dialog', { name: 'Preview import' });
    await expect(preview.getByText('Letter', { exact: true })).toBeVisible();
    await expect(preview.getByText('Drawing', { exact: true })).toBeVisible();
    await expect(preview.getByText(/^Free-form ·/)).toHaveCount(2);
    await preview.getByRole('button', { name: 'Import backup' }).click();
    await expect(fresh.getByText('Workspace imported.')).toBeVisible();
    await fresh.keyboard.press('Escape');
    let current: string | undefined;
    for (const { title, bytes } of originals) {
      const picker = await projects(fresh, current);
      await picker.getByRole('button', { name: new RegExp(`^${title}`) }).click();
      if (title === 'Letter') {
        await openSection(artwork(fresh), 'Artwork');
        await expect(fresh.getByRole('textbox', { name: 'Text', exact: true })).toHaveValue('O');
      }
      await exportButton(fresh).click();
      await expect(fresh.getByRole('button', { name: 'Save 3MF' })).toBeEnabled();
      const design = await downloadProject(fresh);
      expect(await readFile(await design.path())).toEqual(bytes);
      current = title;
    }
  } finally {
    await fresh.close();
  }
});

test('an imported raster project with natural sizing builds at a set width', async ({ page }) => {
  await page.goto('/');
  await workspaceReady(page);
  const original = Buffer.from(
    JSON.stringify({
      stencilator: 1,
      mode: 'freeform',
      source: {
        kind: 'picture',
        name: 'picture.png',
        data: readFileSync(IMAGE).toString('base64')
      },
      freeform: { size: 'natural' }
    })
  );
  await page.getByLabel('Stencilator project file').setInputFiles({
    name: 'Raster.stencilator',
    mimeType: 'application/json',
    buffer: original
  });
  await openSection(settings(page), 'Artwork size');
  await expect(settings(page).getByRole('button', { name: 'Width', exact: true })).toHaveAttribute(
    'aria-pressed',
    'true'
  );
  await expect(settings(page).getByText(/^Resulting size:/)).toBeVisible();
  await saved(page);
  expect(await readFile(await (await downloadProject(page)).path())).toEqual(original);
  await page.reload();
  await openSection(settings(page), 'Artwork size');
  await expect(settings(page).getByText(/^Resulting size:/)).toBeVisible();
});

test('an oversized backup import identifies the file that could not be read', async ({ page }) => {
  await page.goto('/');
  const dialog = await backups(page);
  await dialog.getByLabel('Workspace backup file').evaluate((element) => {
    const input = element as HTMLInputElement;
    const file = new File([''], 'Studio archive.json', { type: 'application/json' });
    Object.defineProperty(file, 'size', { value: 161 * 1024 * 1024 });
    // The native FileList exposes a new File wrapper, so override the getter for this test.
    Object.defineProperty(input, 'files', { value: [file] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
  });
  await expect(dialog.getByRole('alert')).toContainText('“Studio archive.json” is too large');
  await expect(dialog.getByRole('button', { name: 'Choose backup…' })).toBeEnabled();
});

test('a backup can leave out an oversized project and keep the rest', async ({ page }) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  // Seed a valid project with enough JSON whitespace to exceed the backup limit.
  await page.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const request = indexedDB.open('stencilator-workspace');
        request.onerror = () => {
          reject(request.error ?? new Error('The workspace database could not open.'));
        };
        request.onsuccess = () => {
          const db = request.result;
          const tx = db.transaction('projects', 'readwrite');
          const store = tx.objectStore('projects');
          const read = store.getAll();
          read.onsuccess = () => {
            const [original] = read.result as { file: Blob }[];
            if (!original) {
              tx.abort();
              return;
            }
            store.put({
              ...original,
              id: 'oversized',
              title: 'Large studio artwork',
              file: new Blob([original.file, ' '.repeat(32 * 1024 * 1024)])
            });
          };
          tx.oncomplete = () => {
            db.close();
            resolve();
          };
          tx.onabort = () => {
            db.close();
            reject(tx.error ?? new Error('Could not seed the oversized project.'));
          };
        };
      })
  );
  const dialog = await backups(page, 'chart-0');
  await dialog.getByRole('button', { name: 'Download backup', exact: true }).click();
  await expect(dialog.getByText('Large studio artwork', { exact: true })).toBeVisible();
  await expect(dialog.getByText(/32 MiB/)).toContainText('Download project');
  const download = page.waitForEvent('download');
  await dialog.getByRole('button', { name: 'Download the rest of the workspace' }).click();
  const file = await download;
  expect(file.suggestedFilename()).toBe('stencilator-workspace.json');
  expect(JSON.parse(await readFile(await file.path(), 'utf8'))).toMatchObject({
    projects: [{ title: 'chart-0' }]
  });
  await expect(dialog.getByText('Large studio artwork', { exact: true })).toBeVisible();
});

test('an aborted backup snapshot reports the failure and allows a retry', async ({ page }) => {
  await page.goto('/');
  const dialog = await backups(page);
  await page.evaluate(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Restored after the one injected abort.
    const get = IDBObjectStore.prototype.get;
    IDBObjectStore.prototype.get = function (key: IDBValidKey | IDBKeyRange) {
      const request = get.call(this, key);
      const tx = this.transaction;
      if (this.name === 'workspace' && tx.mode === 'readonly' && key === 'preferences') {
        IDBObjectStore.prototype.get = get;
        request.addEventListener('success', () => {
          tx.abort();
        });
      }
      return request;
    };
  });
  const button = dialog.getByRole('button', { name: 'Download backup', exact: true });
  await button.click();
  await expect(dialog.getByRole('alert')).toHaveText('Browser storage is unavailable.');
  expect(await savedName(page, () => button.click())).toBe('stencilator-workspace.json');
});

test('two restores can be backed up as separate files when the workspace outgrows one', async ({
  page
}) => {
  await page.goto('/');
  const dialog = await backups(page);
  const profiles = (offset: number) =>
    Array.from({ length: 300 }, (_, index) => ({
      id: `printer-${String(index + offset)}`,
      name: `Printer ${String(index + offset)}`,
      revision: 1,
      widthMm: 200,
      depthMm: 200
    }));
  for (const offset of [0, 300]) {
    await importBackup(
      page,
      Buffer.from(
        JSON.stringify({
          stencilator_workspace: 1,
          projects: [],
          profiles: profiles(offset),
          preferences: { defaults: {}, theme: 'auto', defaultProfileId: null }
        })
      )
    );
    const preview = page.getByRole('dialog', { name: 'Preview import' });
    await expect(preview.getByText('Add', { exact: true })).toHaveCount(300);
    await preview.getByRole('button', { name: 'Import backup' }).click();
    await expect(dialog).toBeVisible();
  }
  await expect(dialog.getByText('0 projects · 600 printer profiles')).toBeVisible();
  await dialog.getByRole('button', { name: 'Download backup', exact: true }).click();
  const files: string[] = [];
  for (const part of [1, 2]) {
    const file = page.waitForEvent('download');
    await dialog.getByRole('button', { name: `Download file ${String(part)} of 2` }).click();
    const downloaded = await file;
    expect(downloaded.suggestedFilename()).toBe(`stencilator-workspace-${String(part)}-of-2.json`);
    files.push(await downloaded.path());
  }
  await expect(dialog.getByText('Backup downloaded.')).toBeVisible();
  const downloadedIds: string[] = [];
  for (const [index, path] of files.entries()) {
    const bytes = await readFile(path);
    const backup = JSON.parse(bytes.toString('utf8')) as { profiles: { id: string }[] };
    downloadedIds.push(...backup.profiles.map(({ id }) => id));
    await importBackup(page, bytes);
    const preview = page.getByRole('dialog', { name: 'Preview import' });
    await expect(preview.getByText('Skip: already here', { exact: true })).toHaveCount(
      index === 0 ? 500 : 100
    );
    await preview.getByRole('button', { name: 'Back to backup options' }).click();
  }
  expect(downloadedIds.sort()).toEqual(
    [...profiles(0), ...profiles(300)].map(({ id }) => id).sort()
  );
});

test('a workspace connection opened after a blocked request is closed', async ({ page }) => {
  await page.addInitScript(() => {
    const open = indexedDB.open.bind(indexedDB);
    indexedDB.open = (name, version) => {
      const request = open(name, version);
      if (name === 'stencilator-workspace') {
        indexedDB.open = open;
        request.addEventListener('success', () => {
          const db = request.result;
          const close = db.close.bind(db);
          const root = document.documentElement;
          root.dataset.lateOpen = 'open';
          db.close = () => {
            close();
            root.dataset.lateOpen = 'closed';
          };
        });
        // Simulate the blocked event, then let IndexedDB open a real connection.
        queueMicrotask(() => {
          request.dispatchEvent(new Event('blocked'));
        });
      }
      return request;
    };
  });
  await page.goto('/');
  await expect(page.getByRole('region', { name: 'This tab needs to reload' })).toBeVisible();
  await expect(page.locator('html')).toHaveAttribute('data-late-open', 'closed');
});

test('projects can save and reopen without a browser change channel', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(window, 'BroadcastChannel', { value: undefined, configurable: true });
  });
  await page.goto('/');
  await openPicture(page);
  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel('Tile (mm)', { exact: true }).fill('6');
  await saved(page);
  await page.reload();
  await expect(projectTitle(page, 'chart-0')).toBeVisible();
  await expect(page.getByLabel('Tile (mm)', { exact: true })).toHaveValue('6');
});

test('an older tab stops writing when another connection upgrades the database', async ({
  page,
  context
}) => {
  await page.goto('/');
  await openPicture(page);
  await saved(page);
  const other = await context.newPage();
  await other.goto('/');
  await other.evaluate(
    () =>
      new Promise<void>((resolve, reject) => {
        const upgrade = indexedDB.open('stencilator-workspace', 2);
        upgrade.onsuccess = () => {
          upgrade.result.close();
          resolve();
        };
        upgrade.onerror = () => {
          reject(upgrade.error ?? new Error('The database upgrade failed.'));
        };
      })
  );
  const recovery = page.getByRole('region', { name: 'This tab needs to reload' });
  await expect(recovery).toBeVisible();
  await page.clock.install();
  await openSection(settings(page), 'Tile sizing');
  await page.getByLabel('Tile (mm)', { exact: true }).fill('7');
  await page.clock.runFor(1_000);
  const file = page.waitForEvent('download');
  await recovery.getByRole('button', { name: 'Download project' }).click();
  expect((await readFile(await (await file).path())).toString()).toContain('"tile_mm": 7');
  await expect(recovery.getByRole('button', { name: 'Reload app' })).toBeEnabled();
  const reopened = await context.newPage();
  await reopened.goto('/');
  await expect(reopened.getByRole('region', { name: 'This tab needs to reload' })).toBeVisible();
  const stored = await reopened.evaluate(
    () =>
      new Promise<string>((resolve, reject) => {
        const request = indexedDB.open('stencilator-workspace', 2);
        request.onerror = () => {
          reject(request.error ?? new Error('The upgraded workspace database could not open.'));
        };
        request.onsuccess = () => {
          const db = request.result;
          const read = db.transaction('projects').objectStore('projects').getAll();
          read.onerror = () => {
            db.close();
            reject(read.error ?? new Error('The project could not be read.'));
          };
          read.onsuccess = () => {
            db.close();
            const [project] = read.result as { file: Blob }[];
            if (project) void project.file.text().then(resolve, reject);
            else reject(new Error('The saved project is missing from the upgraded database.'));
          };
        };
      })
  );
  expect(stored).toContain('"tile_mm": 5');
});

test('an unavailable 3D view offers to download the project and reload', async ({ page }) => {
  await page.goto('/');
  await openText(page);
  await page.route('**/PrintPreview-*.js', (route) => route.abort());
  await showView(page, 'Print bed');
  await expect(page.getByText(/The 3D view could not load/)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Reload app' })).toBeEnabled();
  expect(
    await savedName(page, () => page.getByRole('button', { name: 'Download project' }).click())
  ).toBe('Text stencil.stencilator');
});

test('the print bed falls back to a working top view without WebGL', async ({ page }) => {
  await page.addInitScript(() => {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- Called below with the original canvas as its receiver.
    const getContext = HTMLCanvasElement.prototype.getContext;
    Object.defineProperty(HTMLCanvasElement.prototype, 'getContext', {
      value(this: HTMLCanvasElement, type: string, settings?: unknown) {
        return type === 'webgl2' ? null : Reflect.apply(getContext, this, [type, settings]);
      }
    });
  });
  await page.goto('/');
  await openFittedPicture(page);
  await showView(page, 'Print bed');
  await expect(page.getByText(/3D is unavailable/)).toBeVisible();
  await expect(bench(page).getByRole('img', { name: /^Stencil 1 .* on a .* bed/ })).toBeVisible();
  await expect(page.getByRole('button', { name: 'Zoom in', exact: true })).toBeEnabled();
  await exportButton(page).click();
  await expect(page.getByRole('button', { name: /Save stencil 1/ })).toBeEnabled();
});

test.describe('narrow workspace', () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  for (const angle of ['Top', '3D']) {
    test(`${angle} lets a finger drag near the first bridge end and tap nearby to place the second`, async ({
      page
    }) => {
      const preview = await observePrintCanvas(page);
      await page.setViewportSize({ width: 1280, height: 844 });
      await page.goto('/');
      await showRaisedPlate(page);
      await page.setViewportSize({ width: 390, height: 844 });
      await page
        .getByRole('navigation', { name: 'Workspace panels' })
        .getByRole('button', { name: 'Canvas', exact: true })
        .click();
      await showView(page, angle);
      await bench(page).getByRole('button', { name: 'Fit part', exact: true }).tap();

      await addPrint(page).tap();
      await addBridge(page).tap();
      await bench(page).getByText('Enter end coordinates', { exact: true }).tap();
      const endX = bench(page).getByLabel('End 1 X (mm)');
      const endY = bench(page).getByLabel('End 1 Y (mm)');
      const secondX = bench(page).getByLabel('End 2 X (mm)');
      await endX.fill('21');
      await endY.fill('21');
      await expect(bench(page).getByRole('status')).toContainText('Place end 2');

      const handle = async () => {
        if (angle === '3D') {
          await expect.poll(async () => (await preview.handles()).count).toBeGreaterThan(0);
          return preview.handles();
        }
        const knob = bench(page).locator('svg.plate .handle .knob');
        await expect(knob).toBeVisible();
        const box = await knob.boundingBox();
        if (!box) throw new Error('The first end is not visible.');
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
      };
      const before = await handle();
      const press = { x: before.x + 16, y: before.y };
      const touch = await page.context().newCDPSession(page);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [press] });
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: [{ ...press, x: press.x + 14 }]
      });
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: [{ ...press, x: press.x + 24 }]
      });
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await touch.detach();

      await expect(secondX).toHaveValue('');
      await expect(endX).not.toHaveValue('21');
      const moved = await handle();
      expect(Math.abs(moved.x - before.x - 24)).toBeLessThan(3);
      expect(Math.abs(moved.y - before.y)).toBeLessThan(3);
      const x = await endX.inputValue();
      const y = await endY.inputValue();
      await page.touchscreen.tap(moved.x - 14, moved.y);
      await expect(bench(page).getByRole('status')).toContainText('Adjust the ends');
      await expect(secondX).not.toHaveValue('');
      await expect(endX).toHaveValue(x);
      await expect(endY).toHaveValue(y);
    });
  }

  for (const angle of ['Top', '3D']) {
    test(`${angle} moves the view, not the bridge, for a finger beside a selected bridge's end`, async ({
      page
    }) => {
      const preview = await observePrintCanvas(page);
      await page.setViewportSize({ width: 1280, height: 844 });
      await page.goto('/');
      await showRaisedPlate(page);
      await showView(page, angle);
      await bench(page).getByRole('button', { name: 'Fit part', exact: true }).click();
      await settings(page)
        .getByRole('region', { name: 'Bridges' })
        .getByRole('button', { name: /^1 · Raised bridge/ })
        .click();
      await expect(bridgeDialog(page)).toBeVisible();
      let end: { x: number; y: number };
      if (angle === '3D') {
        await expect.poll(async () => (await preview.handles()).count).toBeGreaterThan(0);
        end = (await preview.handles()).left;
      } else {
        const box = await bench(page).locator('svg.plate .handle .knob').first().boundingBox();
        if (!box) throw new Error('The end is not visible.');
        end = { x: box.x, y: box.y + box.height / 2 };
      }
      const before = angle === '3D' ? await preview.frame() : '';
      const place = () => bench(page).locator('svg.plate').boundingBox();
      const plate = angle === 'Top' ? await place() : null;
      // Just outside the foot, within the reach a mouse has. A fine contact, as the browser
      // moves a broad one onto the nearest target itself.
      const press = { x: end.x - 2, y: end.y, radiusX: 1, radiusY: 1 };
      const touch = await page.context().newCDPSession(page);
      await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [press] });
      for (const step of [12, 30]) {
        await touch.send('Input.dispatchTouchEvent', {
          type: 'touchMove',
          touchPoints: [{ ...press, x: press.x - step }]
        });
      }
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await touch.detach();
      if (angle === 'Top') await expect.poll(async () => (await place())?.x).not.toBe(plate?.x);
      else await expect.poll(preview.frame).not.toBe(before);
      await expect(settings(page).getByRole('button', { name: 'Restore suggestions' })).toHaveCount(
        0
      );
    });
  }

  test('view choices and downloads are reachable, and support placement uses the panned coordinates', async ({
    page
  }) => {
    await page.goto('/');
    await openText(page);
    await saved(page);
    const projectName = page.getByRole('banner').getByText('Text stencil', { exact: true });
    expect(await projectName.evaluate((name) => name.scrollWidth <= name.clientWidth)).toBe(true);
    const panels = page.getByRole('navigation', { name: 'Workspace panels' });
    await panels.getByRole('button', { name: 'Artwork & paints' }).tap();
    await openSection(artwork(page), 'Artwork');
    await page.getByRole('textbox', { name: 'Text', exact: true }).fill('O');
    await panels.getByRole('button', { name: 'Settings' }).tap();
    await settings(page).getByLabel('About bridges').tap();
    await expect(settings(page).getByText(/Loose pieces, like the centre of an O/)).toBeVisible();
    await openSection(settings(page), 'Bridges');
    const supports = settings(page).getByRole('region', { name: 'Bridges' });
    await supports.getByRole('button', { name: 'Raised', exact: true }).tap();
    // The views live in the canvas panel, which a narrow screen shows on its own.
    await panels.getByRole('button', { name: 'Canvas' }).tap();
    await showBedTop(page);
    await bench(page).getByRole('button', { name: 'Fit part', exact: true }).tap();
    const bridge = bench(page).getByRole('button', { name: '1 · Raised bridge', exact: true });
    await bridge.tap();
    const popover = bridgeDialog(page);
    await expect(popover).toBeVisible();
    await expect
      .poll(async () => {
        const [bridgeBox, popoverBox] = await Promise.all([
          bridge.boundingBox(),
          popover.boundingBox()
        ]);
        return (
          !!bridgeBox &&
          !!popoverBox &&
          (popoverBox.y >= bridgeBox.y + bridgeBox.height ||
            popoverBox.y + popoverBox.height <= bridgeBox.y)
        );
      })
      .toBe(true);
    await popover.getByRole('button', { name: 'Close', exact: true }).tap();
    await addPrint(page).tap();
    await addBridge(page).tap();
    const canvas = page.getByRole('application', { name: 'Print bed' });
    const placement = canvas.locator('svg rect.target');
    // Docking the placement controls resizes the drawing. Wait for it to be
    // stable and able to receive a touch before sending raw screen coordinates.
    await placement.tap({ trial: true });
    const target = await placement.boundingBox();
    if (!target) throw new Error('The plate placement target has no box.');
    const x = target.x + target.width / 2;
    const y = target.y + target.height / 2;
    // Measure the pan independently of any change in the SVG's fitted size.
    const expectPan = (dx: number, dy: number) =>
      expect
        .poll(() =>
          canvas.locator('.scene').evaluate((node) => {
            const matrix = new DOMMatrix(getComputedStyle(node).transform);
            return [matrix.e, matrix.f];
          })
        )
        .toEqual([expect.closeTo(dx, 0), expect.closeTo(dy, 0)]);
    const touch = await page.context().newCDPSession(page);
    await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [{ x, y }] });
    await touch.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: x + 12, y: y + 6 }]
    });
    await expectPan(12, 6);
    await touch.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: x + 24, y: y + 12 }]
    });
    await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await touch.detach();
    await expectPan(24, 12);
    await canvas.press('+');
    await expect(bench(page).getByRole('status')).toContainText('Place end 1');
    const tap = await placement.evaluate((rect: SVGRectElement) => {
      const xy = new DOMPoint(rect.width.baseVal.value / 2, rect.height.baseVal.value / 2);
      const screen = xy.matrixTransform(rect.getScreenCTM() ?? undefined);
      return { x: screen.x, y: screen.y, mm: xy.x };
    });
    await page.touchscreen.tap(tap.x, tap.y);
    await expect(bench(page).getByRole('status')).toContainText('Place end 2');
    expect(Number(await bench(page).getByLabel('End 1 X (mm)').inputValue())).toBeCloseTo(
      tap.mm,
      0
    );
    // A placed end carries a handle, so the second end goes a little to one side.
    await page.touchscreen.tap(tap.x + 40, tap.y);
    await expect(bench(page).getByRole('status')).toContainText('choose Apply to check');
    await bench(page).getByRole('button', { name: 'Apply', exact: true }).tap();
    await expect(bench(page).getByRole('alert')).toBeVisible();
    await bench(page).getByRole('button', { name: 'Cancel', exact: true }).tap();

    await panels.getByRole('button', { name: 'Settings' }).tap();
    await supports.getByRole('button', { name: 'Add bridge', exact: true }).press('Enter');
    await bench(page).getByText('Enter end coordinates', { exact: true }).press('Enter');
    await expect(bench(page).getByLabel('End 1 X (mm)')).toBeVisible();
    await bench(page).getByRole('button', { name: 'Cancel', exact: true }).click();
    await expect(viewButton(page, 'Spray preview')).toBeInViewport();
    await exportButton(page).tap();
    await expect(page.getByRole('button', { name: 'Save 3MF' })).toBeVisible();
    await page.setViewportSize({ width: 1024, height: 768 });
    await backToWorkbench(page).tap();
    await expect(canvas).toBeInViewport();
  });

  test('a finger moving before the second lands does not skew a two-finger pan', async ({
    page
  }) => {
    await page.goto('/');
    await openFittedPicture(page);
    const canvas = page.getByRole('application', { name: 'Canvas view' });
    const bounds = await canvas.boundingBox();
    if (!bounds) throw new Error('The viewport has no box.');
    const left = Math.round(bounds.x + bounds.width / 2 - 50);
    const y = Math.round(bounds.y + bounds.height / 2);
    const transform = () =>
      canvas.locator(':scope > div').evaluate((element) => {
        const matrix = new DOMMatrix(getComputedStyle(element).transform);
        return { scale: matrix.a, x: matrix.e };
      });
    const touch = await page.context().newCDPSession(page);
    const a = (offset: number) => ({ x: left + offset, y, id: 1 });
    const b = (offset: number) => ({ x: left + 100 + offset, y, id: 2 });
    await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [a(0)] });
    await touch.send('Input.dispatchTouchEvent', { type: 'touchMove', touchPoints: [a(4)] });
    expect(await transform()).toEqual({ scale: 1, x: 0 });
    await touch.send('Input.dispatchTouchEvent', { type: 'touchStart', touchPoints: [a(4), b(0)] });
    await touch.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [a(14), b(10)]
    });
    await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
    await touch.detach();
    const moved = await transform();
    expect(moved.scale).toBeCloseTo(1, 5);
    expect(moved.x).toBeCloseTo(10, 5);

    await canvas.press('0');
    await page.mouse.move(left, y);
    await page.mouse.down();
    await page.mouse.move(left + 4, y);
    expect(await transform()).toEqual({ scale: 1, x: 0 });
    await page.mouse.move(left + 10, y);
    await page.mouse.up();
    expect(await transform()).toEqual({ scale: 1, x: 10 });
  });

  test('two-finger panning preserves zoom at the limits', async ({ page }) => {
    await page.goto('/');
    await openFittedPicture(page);
    const canvas = page.getByRole('application', { name: 'Canvas view' });
    const scene = canvas.locator(':scope > div');
    const transform = () =>
      scene.evaluate((element) => {
        const matrix = new DOMMatrix(getComputedStyle(element).transform);
        return { scale: matrix.a, x: matrix.e };
      });
    const limits = [
      { scale: 10, key: '+', expand: true },
      { scale: 0.3, key: '-', expand: false }
    ];
    for (const { scale, key, expand } of limits) {
      await canvas.press('0');
      for (let step = 0; step < 13; step++) await canvas.press(key);
      const start = await transform();
      expect(start.scale).toBe(scale);
      const bounds = await canvas.boundingBox();
      if (!bounds) throw new Error('The viewport has no box.');
      const left = Math.round(bounds.x + bounds.width / 2 - 50);
      const y = Math.round(bounds.y + bounds.height / 2);
      const points = (a: number, b: number) => [
        { x: left + a, y, id: 1 },
        { x: left + 100 + b, y, id: 2 }
      ];
      const touch = await page.context().newCDPSession(page);
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchStart',
        touchPoints: points(0, 0)
      });
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: expand ? points(0, 10) : points(10, 0)
      });
      expect((await transform()).scale).toBe(scale);
      await touch.send('Input.dispatchTouchEvent', {
        type: 'touchMove',
        touchPoints: points(10, 10)
      });
      await touch.send('Input.dispatchTouchEvent', { type: 'touchEnd', touchPoints: [] });
      await touch.detach();
      const moved = await transform();
      expect(moved.scale).toBe(scale);
      expect(moved.x - start.x).toBeCloseTo(10, 0);
    }
  });
});
