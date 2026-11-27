import { render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { FaceOption } from '../../generated/FaceOption';
import { CardTargetDialog } from './CardTargetDialog';
import { ColorChoiceDialog } from './ColorChoiceDialog';
import { CopyChoiceDialog } from './CopyChoiceDialog';
import { CrewChoiceDialog } from './CrewChoiceDialog';
import { FaceChoiceDialog } from './FaceChoiceDialog';
import { ModeChoiceDialog } from './ModeChoiceDialog';
import { OptionalAbilityDialog } from './OptionalAbilityDialog';
import { PassPriorityControl } from './PassPriorityControl';
import { PayUnlessDialog } from './PayUnlessDialog';
import { ReplacementChoiceDialog } from './ReplacementChoiceDialog';
import { SacrificeChoiceDialog } from './SacrificeChoiceDialog';
import { TriggerOrderDialog } from './TriggerOrderDialog';
import { WardPayDialog } from './WardPayDialog';
import { XValueDialog } from './XValueDialog';

const cancelButton = () => screen.queryByRole('button', { name: 'Cancel' });

const face: FaceOption = {
  faceIndex: 0,
  name: 'Test Spark',
  manaCost: null,
  isLand: false,
  isFused: false,
  isPrototyped: false,
  isKicked: false,
  isAlternative: false,
};

/** Dialogs for the steps of casting a spell, which show Cancel exactly when the engine allows it. */
const castDialogs: [string, (onCancel: (() => void) | undefined) => React.ReactElement][] = [
  [
    'ModeChoiceDialog',
    (onCancel) => (
      <ModeChoiceDialog
        modes={['One.', 'Two.']}
        minModes={1}
        maxModes={1}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    ),
  ],
  [
    'XValueDialog',
    (onCancel) => <XValueDialog min="0" max={null} onConfirm={vi.fn()} onCancel={onCancel} />,
  ],
  [
    'SacrificeChoiceDialog',
    (onCancel) => (
      <SacrificeChoiceDialog
        options={[[1, '1']]}
        count="1"
        nameOf={() => 'Test Squire'}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    ),
  ],
  [
    'CrewChoiceDialog',
    (onCancel) => (
      <CrewChoiceDialog
        options={[[1, '1', 2]]}
        power={2}
        nameOf={() => 'Test Squire'}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    ),
  ],
  [
    'FaceChoiceDialog',
    (onCancel) => (
      <FaceChoiceDialog
        options={[face, { ...face, faceIndex: 1, name: 'Test Kindling' }]}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    ),
  ],
  [
    'CardTargetDialog',
    (onCancel) => (
      <CardTargetDialog
        options={[{ id: 1, name: 'Test Bear' }]}
        prompt="Choose a creature card"
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />
    ),
  ],
];

describe('Cancel in the dialogs of casting', () => {
  it.each(castDialogs)('%s shows Cancel only when it can undo the cast', (_name, dialog) => {
    const { unmount } = render(dialog(undefined));
    expect(cancelButton()).toBeNull();
    unmount();
    const onCancel = vi.fn();
    render(dialog(onCancel));
    expect(cancelButton()).toBeInTheDocument();
  });
});

describe('Cancel in the dialogs of mandatory choices', () => {
  const mandatory: [string, React.ReactElement][] = [
    [
      'ColorChoiceDialog',
      <ColorChoiceDialog options={['black']} amount="1" mode="same" onConfirm={vi.fn()} />,
    ],
    ['OptionalAbilityDialog', <OptionalAbilityDialog sourceName="Test Mage" onAnswer={vi.fn()} />],
    [
      'ReplacementChoiceDialog',
      <ReplacementChoiceDialog
        options={[{ effectId: 1n, sourceName: 'Test Void', description: 'Exile it instead.' }]}
        onChoose={vi.fn()}
      />,
    ],
    [
      'TriggerOrderDialog',
      <TriggerOrderDialog
        groups={[
          {
            sourceId: 1,
            sourceName: 'Test Raider',
            abilityIndex: 0,
            qty: '1',
            text: 'Whenever ~ attacks, draw a card.',
          },
        ]}
        onConfirm={vi.fn()}
      />,
    ],
    ['PayUnlessDialog', <PayUnlessDialog cost={[]} onAnswer={vi.fn()} />],
    ['WardPayDialog', <WardPayDialog cost={[]} onAnswer={vi.fn()} />],
    [
      'CopyChoiceDialog',
      <CopyChoiceDialog options={[{ id: 1, name: 'Test Bear' }]} onConfirm={vi.fn()} />,
    ],
  ];

  it.each(mandatory)('%s has no Cancel button', (_name, dialog) => {
    render(dialog);
    expect(cancelButton()).toBeNull();
  });
});

describe('Cancel in the priority panel', () => {
  const panel = (props: {
    isTargeting?: boolean;
    isPayMana?: boolean;
    onCancelCast?: () => void;
  }) => <PassPriorityControl priorityPlayerName="Seat 1" canPass onPass={vi.fn()} {...props} />;

  it('shows Cancel while targeting or paying when the engine allows it', () => {
    const { unmount } = render(panel({ isTargeting: true, onCancelCast: vi.fn() }));
    expect(cancelButton()).toBeInTheDocument();
    unmount();
    render(panel({ isPayMana: true, onCancelCast: vi.fn() }));
    expect(cancelButton()).toBeInTheDocument();
  });

  it('hides Cancel for a mandatory choice of targets', () => {
    render(panel({ isTargeting: true }));
    expect(cancelButton()).toBeNull();
  });

  it('never shows Cancel outside targeting and payment', () => {
    render(panel({ onCancelCast: vi.fn() }));
    expect(cancelButton()).toBeNull();
  });
});
