import type { Locator, Page } from '@playwright/test';
import { expect } from '../../e2e/fixtures';
import {
  creature,
  currentView,
  passButton,
  passUntil,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  takeSeat,
  tile,
} from '../../e2e/table_helpers';
import type { KeywordId } from '../../src/generated/KeywordId';
import type { TokenDef } from '../../src/generated/TokenDef';
import { video, type VideoSubject } from '../video';

export const COMBAT_DECK = 'Video Combat Deck';

export function token(
  name: string,
  power: number,
  toughness: number,
  keywords: KeywordId[] = [],
  more: Partial<TokenDef> = {},
): TokenDef {
  return { ...creature(name, power, [...keywords, 'haste']), toughness, ...more };
}

export interface Fight {
  attackers: TokenDef[];
  blockers: TokenDef[];
  attack: string;
  /** The blocks: the caption, then each blocker with its attacker. */
  block: string;
  blocks?: [blocker: string, attacker: string][];
  result: string;
}

const other = (page: Page, name: string): Locator => tile(page, 'other', name);
const mine = (page: Page, name: string): Locator => tile(page, 'viewer', name);

export async function fightVideo(page: Page, subject: VideoSubject, fight: Fight) {
  await seedDeck(page.request, COMBAT_DECK, '40 Synthetic Plains');
  const { me, opp } = await startSandboxGame(page, [COMBAT_DECK, COMBAT_DECK]);
  for (const [seat, definitions] of [
    [me, fight.attackers],
    [opp, fight.blockers],
  ] as const) {
    for (const definition of definitions) {
      await sendDecision(page, { action: 'createTokens', seat, definition, qty: '1' }, true);
    }
  }
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await switchPov(page, me.toString());

  await video(page, subject, async (step) => {
    await step(fight.attack, async () => {
      for (const { name } of fight.attackers) await mine(page, name).click();
      await page.getByRole('button', { name: /^Attack \(/ }).click();
    });
    await passUntil(page, (view) => view.step === 'declareBlockers');
    await switchPov(page, opp.toString());
    await step(fight.block, async () => {
      for (const [blocker, attacker] of fight.blocks ?? []) {
        await mine(page, blocker).click();
        await other(page, attacker).click();
      }
      await page.getByRole('button', { name: /^(No blockers|Block)/ }).click();
    });
    await switchPov(page, me.toString());
    await step(fight.result, async () => {
      await expect(passButton(page)).toBeEnabled({ timeout: 10_000 });
      await passButton(page).click();
      await expect
        .poll(async () => (await currentView(page))?.step, { timeout: 10_000 })
        .not.toBe('declareBlockers');
    });
  });
}
