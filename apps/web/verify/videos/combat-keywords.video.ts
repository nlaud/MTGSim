import { test } from '../../e2e/fixtures';
import { fightVideo, token } from './combat';

const FEATURE = 'combat-keywords';

test.describe.configure({ timeout: 120_000 });

test('702.2 deathtouch', async ({ page }) => {
  await fightVideo(
    page,
    {
      feature: FEATURE,
      rule: '702.2',
      title: 'Deathtouch',
      caption: 'A 1/1 with deathtouch destroys the 5/5 that blocks it.',
    },
    {
      attackers: [token('Venom Imp', 1, 1, ['deathtouch'])],
      blockers: [token('Big Ogre', 5, 5)],
      attack: 'The 1/1 with deathtouch attacks',
      block: 'Seat 2 blocks with a 5/5',
      blocks: [['Big Ogre', 'Venom Imp']],
      result: 'One damage is enough: both creatures die',
    },
  );
});
