import { expect, test } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  currentView,
  makeTokens,
  moveCard,
  passOnce,
  passUntil,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
  tile,
} from './table_helpers';

const DECK = 'UI2 Permanents Deck';
const VEHICLE_DECK = 'UI2 Vehicle Deck';
const ATTACK_DECK = 'UI2 Attack Deck';

test.describe('Phase 4 table: attachments, Vehicles, Sagas, planeswalkers and battles', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      DECK,
      ['14 Synthetic Squire', '13 Synthetic Rampart', '13 Synthetic Blade'].join('\n'),
    );
    await seedDeck(
      request,
      VEHICLE_DECK,
      ['14 Synthetic Plains', '13 Synthetic Skiff', '13 Synthetic Chronicle'].join('\n'),
    );
    await seedDeck(
      request,
      ATTACK_DECK,
      ['14 Synthetic Squire', '13 Synthetic Sage', '13 Synthetic Bastion'].join('\n'),
    );
  });

  test('an Aura and Equipment are tucked under their creature', async ({ page }) => {
    const { me } = await startSandboxGame(page, [DECK, DECK], {
      needs: [CARD.squire, CARD.rampart, CARD.blade],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    // Cast the Aura on the creature: the prompt names what the Aura can enchant.
    await clickHandCard(page, 'Synthetic Rampart');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target: a creature/);
    await expect(page.getByLabel('Rules text')).toContainText('Enchanted creature gets +2/+2.');
    await takeScreenshot(page, 'target-text-aura.png');
    const squire = tile(page, 'viewer', 'Synthetic Squire');
    await squire.click();
    await passOnce(page);
    const rampart = squire.locator('.bf-attach', { hasText: 'Synthetic Rampart' });
    await expect(rampart).toBeVisible({ timeout: 10000 });
    await expect(squire.locator('.pt')).toHaveText('4/4');
    await takeScreenshot(page, 'phase4-aura-attached.png');

    // Hovering the Aura outlines its host.
    await rampart.hover();
    await expect(squire.locator('.face')).toHaveCSS('outline-color', 'rgb(90, 168, 227)');
    await takeScreenshot(page, 'phase4-aura-hover-host.png');

    // Cast the Equipment, then equip it to the creature.
    await clickHandCard(page, 'Synthetic Blade');
    await passOnce(page);
    const blade = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Blade' });
    await expect(blade).toBeVisible({ timeout: 10000 });
    await blade.click();
    const equip = page.locator('.ability-menu .ability-item.legal');
    await expect(equip.locator('.ability-badge')).toHaveText('Equip');
    await equip.click();
    await expect(page.locator('.pass-status')).toHaveText(/Choose target: a creature you control/);
    await expect(page.getByLabel('Rules text')).toContainText('Equip {0}');
    await takeScreenshot(page, 'target-text-equip.png');
    await squire.click();
    await passOnce(page);
    await expect(squire.locator('.bf-attach')).toHaveCount(2, { timeout: 10000 });
    await expect(squire.locator('.pt')).toHaveText('5/5');
    await takeScreenshot(page, 'phase4-equipment-attached.png');
  });

  test('a Saga shows its chapter and a Vehicle is crewed by a pile and attacks', async ({
    page,
  }) => {
    // The test plays through a whole turn cycle.
    test.setTimeout(120_000);
    const { me, opp } = await startSandboxGame(page, [VEHICLE_DECK, VEHICLE_DECK], {
      needs: [CARD.skiff, CARD.chronicle],
    });
    // A pile of creatures that will crew, ready for the turn after the next.
    await makeTokens(page, 'Synthetic Squire', me, '5');
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await clickHandCard(page, 'Synthetic Skiff');
    await passOnce(page);
    await clickHandCard(page, 'Synthetic Chronicle');
    await passOnce(page);
    const saga = tile(page, 'viewer', 'Synthetic Chronicle');
    await expect(saga.locator('.badge-lore')).toHaveText('Lore 1/3', { timeout: 10000 });
    await expect(saga.locator('.badge-lore')).toHaveAttribute('title', 'Chapter 1 of 3');
    await takeScreenshot(page, 'phase4-saga-chapter-1.png');

    // On the next turn of this player the Saga reaches chapter 2, after the draw step.
    await passUntil(
      page,
      (view) => view.turnNumber >= 3 && view.activePlayer === me && view.step === 'preCombatMain',
    );
    await expect(saga.locator('.badge-lore')).toHaveText('Lore 2/3', { timeout: 10000 });
    await takeScreenshot(page, 'phase4-saga-chapter-2.png');

    // Crew the Vehicle: the game taps one creature of the pile, which splits the pile.
    const skiff = tile(page, 'viewer', 'Synthetic Skiff');
    // The Vehicle has a crew ability the player can activate, so it glows. A creature with no
    // ability does not.
    await expect(skiff).toHaveClass(/can-activate/);
    await expect(tile(page, 'viewer', 'Synthetic Squire')).not.toHaveClass(/can-activate/);
    await takeScreenshot(page, 'phase4-vehicle-glows.png');
    await skiff.click();
    const crew = page.locator('.ability-menu .ability-item.legal');
    await expect(crew.locator('.ability-badge')).toHaveText('Crew');
    await expect(crew.locator('.ability-cost')).toHaveText('Crew 1');
    await crew.click();
    // The player clicks the creatures to tap on the table: one of the pile.
    await expect(page.locator('.pass-status')).toHaveText(
      'Crew 1: tap creatures with power 1 or more (0 chosen)',
    );
    await tile(page, 'viewer', 'Synthetic Squire').click();
    const howMany = page.getByRole('dialog', { name: 'Crew with Synthetic Squire' });
    await howMany.getByRole('button', { name: 'Crew with 1' }).click();
    await expect(page.locator('.pass-status')).toHaveText(
      'Crew 1: tap creatures with power 1 or more (2 chosen)',
    );
    await takeScreenshot(page, 'phase4-crew-picked.png');
    await page.getByRole('button', { name: 'Crew', exact: true }).click();
    await passOnce(page);
    // The Vehicle is a creature until end of turn, so it moves to the creature lane.
    const creatures = page.locator('.viewer-seat-area .creature-lane');
    const crewed = creatures.locator('.bf-tile', { hasText: 'Synthetic Skiff' });
    await expect(crewed).toBeVisible({ timeout: 10000 });
    await expect(crewed.locator('.pt')).toHaveText('3/3');
    await expect(
      creatures.locator('.bf-tile.tapped', { hasText: 'Synthetic Squire' }),
    ).toHaveAttribute('data-qty', '1');
    await expect(
      creatures.locator('.bf-tile:not(.tapped)', { hasText: 'Synthetic Squire' }),
    ).toHaveAttribute('data-qty', '4');
    await takeScreenshot(page, 'phase4-vehicle-crewed.png');

    // Attack with the crewed Vehicle.
    await passUntil(page, (view) => view.step === 'declareAttackers');
    await crewed.click();
    const attackBtn = page.getByRole('button', { name: /^Attack \(1\)/ });
    await expect(attackBtn).toBeVisible({ timeout: 5000 });
    await attackBtn.click();
    // The game has taken the attack when it logs it, not when the button goes away.
    await expect
      .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
      .toContain('attacks Seat 2 with');
    await passUntil(page, (view) => view.step === 'endOfCombat');
    await expect(page.locator('.other-seats .who .life')).toHaveText('17', { timeout: 15000 });
    await takeScreenshot(page, 'phase4-vehicle-attacked.png');
    const view = (await currentView(page)) as SeatView;
    expect(view.players[opp]?.life).toBe('17');

    // At the end of the turn the Vehicle stops being a creature and goes back to its row.
    await passUntil(page, (v) => v.turnNumber >= 4);
    await expect(creatures.locator('.bf-tile', { hasText: 'Synthetic Skiff' })).toHaveCount(0);
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Skiff' }),
    ).toBeVisible();
  });

  test('attackers choose a planeswalker or a battle to attack', async ({ page }) => {
    // Three seats play two turns before the attack.
    test.setTimeout(120_000);
    const { me, opp, third } = await startSandboxGame(
      page,
      [ATTACK_DECK, ATTACK_DECK, ATTACK_DECK],
      { needs: [CARD.sage, CARD.bastion] },
    );
    // The third seat attacks: its creatures are not summoning sick on its turn.
    await makeTokens(page, 'Synthetic Squire', third, '1');
    await makeTokens(page, 'Synthetic Raider', third, '3');
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Sage');
    await passOnce(page);
    await clickHandCard(page, 'Synthetic Bastion');
    await passOnce(page);

    // With two opponents, the controller of a Siege chooses which one protects it.
    const protector = page.locator('.named-choice-dialog');
    await expect(protector).toBeVisible({ timeout: 10000 });
    await expect(protector).toContainText('Choose a protector');
    await expect(protector.locator('.color-pick')).toHaveCount(2);
    await takeScreenshot(page, 'battle-protector-choice.png');
    await protector.getByRole('button', { name: `Seat ${(opp + 1).toString()}` }).click();
    await expect(protector).toBeHidden();

    const sage = tile(page, 'viewer', 'Synthetic Sage');
    await expect(sage.locator('.badge-loyalty')).toHaveText('Loyalty 3', { timeout: 10000 });
    const bastion = tile(page, 'viewer', 'Synthetic Bastion');
    await expect(bastion.locator('.badge-defense')).toHaveText('Defense 4');
    // The chosen opponent protects the battle.
    await expect(bastion.locator('.badge-protector')).toHaveText(
      `Prot Seat ${(opp + 1).toString()}`,
    );
    await expect(bastion.locator('.badge-protector')).toHaveAttribute(
      'title',
      `Protected by Seat ${(opp + 1).toString()}`,
    );
    await takeScreenshot(page, 'phase4-battle-and-planeswalker.png');

    // Play on to the turn of the third seat and its attack.
    await passUntil(
      page,
      (view) => view.activePlayer === third && view.step === 'declareAttackers',
    );
    await switchPov(page, third.toString());
    await tile(page, 'viewer', 'Synthetic Squire').click();
    // The planeswalker and the battle light up as targets for the attacker.
    const sageTile = page.locator('.other-seats .bf-tile.attack-target', {
      hasText: 'Synthetic Sage',
    });
    const bastionTile = page.locator('.other-seats .bf-tile.attack-target', {
      hasText: 'Synthetic Bastion',
    });
    await expect(sageTile).toBeVisible();
    await expect(bastionTile).toBeVisible();
    await takeScreenshot(page, 'phase4-attack-targets.png');
    await sageTile.click();
    await expect(page.locator('.pass-btn.combat-btn')).toContainText('Attack (1)');

    // A pile chooses its target in the dialog.
    await tile(page, 'viewer', 'Synthetic Raider').click();
    const dialog = page.getByRole('dialog', { name: /Attack with Synthetic Raider/ });
    await dialog.getByLabel('How many Synthetic Raider').fill('1');
    await dialog
      .getByLabel('Defending player or permanent')
      .selectOption({ label: 'Synthetic Bastion (battle)' });
    await dialog.getByRole('button', { name: /^Attack with 1/ }).click();
    await expect(page.locator('.pass-btn.combat-btn')).toContainText('Attack (2)');
    await takeScreenshot(page, 'phase4-attack-declared.png');
    await page.locator('.pass-btn.combat-btn').click();

    // Play goes on through the blockers and the damage. Nobody can block.
    await passUntil(page, (view) => view.step === 'endOfCombat');
    await switchPov(page, me.toString());
    // Combat damage wears down the planeswalker and the battle.
    await expect(tile(page, 'viewer', 'Synthetic Sage').locator('.badge-loyalty')).toHaveText(
      'Loyalty 1',
      { timeout: 15000 },
    );
    await expect(tile(page, 'viewer', 'Synthetic Bastion').locator('.badge-defense')).toHaveText(
      'Defense 2',
    );
    await takeScreenshot(page, 'phase4-attack-damage.png');
  });
});
