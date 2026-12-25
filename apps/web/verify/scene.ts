import type { Page } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  creature,
  moveCard,
  resolveWhatWasCast,
  sendDecision,
  startSandboxGame,
  switchPov,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import type { Need } from '../e2e/table_helpers';

type CardKey = keyof typeof CARD;

export interface SceneCards {
  hand?: CardKey[];
  battlefield?: CardKey[];
  graveyard?: CardKey[];
  creatures?: string[];
  otherHand?: CardKey[];
  otherBattlefield?: CardKey[];
  seats?: 2 | 3;
}

function needsOf(keys: readonly CardKey[]): Need[] {
  return [...new Set(keys)].map((key) => [CARD[key], keys.filter((other) => other === key).length]);
}

async function placeFromHand(
  page: Page,
  seat: number,
  zone: 'battlefield' | 'graveyard',
  keys: readonly CardKey[] = [],
) {
  for (const key of keys) await moveCard(page, CARD[key], 'hand', zone, seat);
}

export async function startScene(page: Page, deck: string, cards: SceneCards) {
  const { hand = [], battlefield = [], graveyard = [], creatures = [] } = cards;
  const { otherHand = [], otherBattlefield = [], seats = 2 } = cards;
  const { me, opp, third } = await startSandboxGame(page, Array<string>(seats).fill(deck), {
    needs: needsOf([...hand, ...battlefield, ...graveyard]),
    otherNeeds: needsOf([...otherHand, ...otherBattlefield]),
  });
  await takeSeat(page, me);
  await switchPov(page, 'sandbox');
  await placeFromHand(page, me, 'battlefield', battlefield);
  await placeFromHand(page, me, 'graveyard', graveyard);
  await placeFromHand(page, opp, 'battlefield', otherBattlefield);
  for (const name of creatures) {
    await sendDecision(
      page,
      { action: 'createTokens', seat: me, definition: creature(name, 2), qty: '1' },
      true,
    );
  }
  await takeSeat(page, me);
  for (const name of creatures) await tile(page, 'viewer', name).waitFor();
  return { me, opp, third };
}

export async function castAndResolve(page: Page, seat: number, name: string) {
  await clickHandCard(page, name);
  await resolveWhatWasCast(page);
  await switchPov(page, seat.toString());
}

export async function pointerAway(page: Page) {
  await page.mouse.move(5, 5);
}
