# Card faces

Cards that have more than one face or that combine: face-down permanents, transforming and modal double-faced cards, split cards and Adventures, meld pairs, mutated and merged permanents, and copies.

## Sub-features

- The Choose face dialog: cast face down, cast a half of a split card, an Adventure, a face of a modal double-faced card, a kicked spell.
- A face-down permanent: a card back with Face-down 2/2. Its controller sees the real card in the zoom, with the cost to turn it face up. It glows, and a click turns it face up.
  The zoom loses that note as the permanent turns face up under the pointer (`verify/table-wording.spec.ts`).
- A transforming card: its front face, a zoom with both faces, and its back face after it transforms.
- A modal double-faced card played as its land face.
- A split card cast as one half. A single-faced or split card shows one image in the zoom.
- A meld pair, and the combined card after they meld.
- Mutate: the spell targets a creature on the table, asks over or under, and the merged permanent shows the cards under it.
- A merged permanent that leaves: its cards are put in order, and the card that keeps the stickers is picked.
- A copy: a token copy or a clone shows the art of what it copies.

## How to get to it (user POV)

1. Click a card with more than one way to cast it. The Choose face dialog opens.
2. Pick the face and Confirm, then pay and pass.
3. Click the permanent to use the ability that transforms, melds or turns it face up.

## Driving it with Playwright

- Journey: `apps/web/verify/card-faces.spec.ts`.
- The dialog: `getByRole('dialog', { name: /Choose face/ })`, its faces as radios, and Confirm.
- Face-down tile: `.viewer-seat-area .bf-tile.face-down`. Merged tile: `.bf-tile.merged`.
- Cards: Synthetic Maskling (face down), Synthetic Dawn // Synthetic Dusk (transforms), Synthetic Burst // Synthetic Haven (modal double-faced), Synthetic Hound and Synthetic Hunter (meld into Synthetic Chimera), Synthetic Gnawer and Synthetic Mutant (mutate).
- The e2e checks: `e2e/m3_facedown.spec.ts`, `e2e/phase4_multiface.spec.ts`, `e2e/m4_class_meld.spec.ts`, `e2e/m6_mutate.spec.ts`, `e2e/table_copy_art.spec.ts`, `e2e/table_card_images.spec.ts`.

## Gotchas

- The invented cards have plain pictures, the same on both faces. To check the art of a real two-faced card or a Room, use a journey in `verify/real` (local only).
- Casting face down needs mana: move lands to the battlefield first with `moveCard` in the Sandbox view.
- The zoom of a two-faced card shows both faces side by side. Capture it with the whole table as the part.
