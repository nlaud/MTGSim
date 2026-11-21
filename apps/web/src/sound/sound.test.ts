import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  generateVariation,
  getMuted,
  handleClick,
  handlePointerOver,
  handleUserGesture,
  initSoundListeners,
  isConfirmElement,
  isElementDisabled,
  playSound,
  resetSoundManagerStateForTesting,
  setAudioContextForTesting,
  setMuted,
  synthesizeSound,
  toggleMuted,
  type SoundKind,
} from './index';

// --- Fake Web Audio API Implementation ---

class FakeAudioParam {
  value: number;
  setValueAtTime = vi.fn((val: number) => {
    this.value = val;
    return this;
  });
  linearRampToValueAtTime = vi.fn((val: number) => {
    this.value = val;
    return this;
  });
  exponentialRampToValueAtTime = vi.fn((val: number) => {
    this.value = val;
    return this;
  });
  constructor(initial = 0) {
    this.value = initial;
  }
}

class FakeAudioNode {
  connect = vi.fn();
  disconnect = vi.fn();
}

class FakeGainNode extends FakeAudioNode {
  gain = new FakeAudioParam(1);
}

class FakeOscillatorNode extends FakeAudioNode {
  type: OscillatorType = 'sine';
  frequency = new FakeAudioParam(440);
  start = vi.fn();
  stop = vi.fn();
  onended: (() => void) | null = null;
}

class FakeBiquadFilterNode extends FakeAudioNode {
  type: BiquadFilterType = 'lowpass';
  frequency = new FakeAudioParam(1000);
}

class FakeAudioContext {
  state: AudioContextState = 'suspended';
  currentTime = 0;
  destination = new FakeAudioNode();
  createdOscillators: FakeOscillatorNode[] = [];
  createdGains: FakeGainNode[] = [];
  createdFilters: FakeBiquadFilterNode[] = [];

  createGain = vi.fn(() => {
    const node = new FakeGainNode();
    this.createdGains.push(node);
    return node as unknown as GainNode;
  });

  createOscillator = vi.fn(() => {
    const node = new FakeOscillatorNode();
    this.createdOscillators.push(node);
    return node as unknown as OscillatorNode;
  });

  createBiquadFilter = vi.fn(() => {
    const node = new FakeBiquadFilterNode();
    this.createdFilters.push(node);
    return node as unknown as BiquadFilterNode;
  });

  resume = vi.fn(() => {
    this.state = 'running';
    return Promise.resolve();
  });

  close = vi.fn(() => {
    this.state = 'closed';
    return Promise.resolve();
  });
}

describe('sound module', () => {
  let fakeCtx: FakeAudioContext;

  beforeEach(() => {
    vi.restoreAllMocks();
    resetSoundManagerStateForTesting();
    try {
      localStorage.clear();
    } catch {
      // Ignore
    }
    fakeCtx = new FakeAudioContext();
    setAudioContextForTesting(fakeCtx as unknown as AudioContext);
  });

  afterEach(() => {
    setAudioContextForTesting(null);
    document.body.innerHTML = '';
  });

  describe('variation', () => {
    const kinds: SoundKind[] = ['hover', 'click', 'confirm'];

    it.each(kinds)('generates factors within expected bounds for %s', (kind) => {
      for (let i = 0; i < 30; i++) {
        const v = generateVariation(kind);
        // Pitch factor: +-5% (0.95 to 1.05)
        expect(v.pitchFactor).toBeGreaterThanOrEqual(0.95);
        expect(v.pitchFactor).toBeLessThanOrEqual(1.05);

        // Volume factor: +-10% (0.90 to 1.10)
        expect(v.volumeFactor).toBeGreaterThanOrEqual(0.9);
        expect(v.volumeFactor).toBeLessThanOrEqual(1.1);

        // Length factor: +-10% (0.90 to 1.10)
        expect(v.lengthFactor).toBeGreaterThanOrEqual(0.9);
        expect(v.lengthFactor).toBeLessThanOrEqual(1.1);

        // Cutoff factor: +-10% (0.90 to 1.10)
        expect(v.cutoffFactor).toBeGreaterThanOrEqual(0.9);
        expect(v.cutoffFactor).toBeLessThanOrEqual(1.1);
      }
    });

    it('synthesizes hover sound with fast fade and high pitch', () => {
      const params = synthesizeSound(fakeCtx as unknown as AudioContext, 'hover');
      expect(params).not.toBeNull();
      if (!params) throw new Error('Expected params to be non-null');
      expect(params.kind).toBe('hover');
      // Hover: ~25 ms base duration (0.025s * lengthFactor)
      expect(params.duration).toBeGreaterThanOrEqual(0.025 * 0.9);
      expect(params.duration).toBeLessThanOrEqual(0.025 * 1.1);
      // High pitch: ~1200 Hz
      expect(params.pitches[0]).toBeGreaterThanOrEqual(1200 * 0.95);
      expect(params.pitches[0]).toBeLessThanOrEqual(1200 * 1.05);

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      const osc = fakeCtx.createdOscillators[0];
      expect(osc).toBeDefined();
      if (!osc) throw new Error('Expected osc to be defined');
      expect(osc.type).toBe('sine');
      expect(osc.start).toHaveBeenCalledWith(fakeCtx.currentTime);
      expect(osc.stop).toHaveBeenCalledWith(fakeCtx.currentTime + params.duration);
    });

    it('synthesizes click sound with pitch drop and short duration', () => {
      const params = synthesizeSound(fakeCtx as unknown as AudioContext, 'click');
      expect(params).not.toBeNull();
      if (!params) throw new Error('Expected params to be non-null');
      expect(params.kind).toBe('click');
      // Click: ~50 ms base duration (0.050s * lengthFactor)
      expect(params.duration).toBeGreaterThanOrEqual(0.05 * 0.9);
      expect(params.duration).toBeLessThanOrEqual(0.05 * 1.1);
      // Pitch drop: start ~480 Hz, end ~360 Hz
      const startPitch = params.pitches[0];
      const endPitch = params.pitches[1];
      expect(startPitch).toBeDefined();
      expect(endPitch).toBeDefined();
      if (startPitch !== undefined && endPitch !== undefined) {
        expect(startPitch).toBeGreaterThan(endPitch);
      }

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      const osc = fakeCtx.createdOscillators[0];
      expect(osc).toBeDefined();
      expect(osc?.type).toBe('triangle');
    });

    it('synthesizes confirm sound with two rising notes and ~180 ms duration', () => {
      const params = synthesizeSound(fakeCtx as unknown as AudioContext, 'confirm');
      expect(params).not.toBeNull();
      if (!params) throw new Error('Expected params to be non-null');
      expect(params.kind).toBe('confirm');
      // Confirm: ~180 ms base duration (0.180s * lengthFactor)
      expect(params.duration).toBeGreaterThanOrEqual(0.18 * 0.9);
      expect(params.duration).toBeLessThanOrEqual(0.18 * 1.1);
      // Two rising notes: note 2 pitch > note 1 pitch
      const note1 = params.pitches[0];
      const note2 = params.pitches[1];
      expect(note1).toBeDefined();
      expect(note2).toBeDefined();
      if (note1 !== undefined && note2 !== undefined) {
        expect(note2).toBeGreaterThan(note1);
      }

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      const osc = fakeCtx.createdOscillators[0];
      expect(osc).toBeDefined();
      expect(osc?.type).toBe('sine');
    });
  });

  describe('no exact repeat', () => {
    it.each(['hover', 'click', 'confirm'] as SoundKind[])(
      'never repeats the exact same values twice in a row for %s',
      (kind) => {
        let prev = generateVariation(kind);
        for (let i = 0; i < 40; i++) {
          const next = generateVariation(kind);
          const isIdentical =
            prev.pitchFactor === next.pitchFactor &&
            prev.volumeFactor === next.volumeFactor &&
            prev.lengthFactor === next.lengthFactor &&
            prev.cutoffFactor === next.cutoffFactor;
          expect(isIdentical).toBe(false);
          prev = next;
        }
      },
    );
  });

  describe('throttle', () => {
    it('plays hover sound once per element entered and throttles within 40 ms', () => {
      const btn1 = document.createElement('button');
      btn1.textContent = 'Button 1';
      const btn2 = document.createElement('button');
      btn2.textContent = 'Button 2';
      document.body.appendChild(btn1);
      document.body.appendChild(btn2);

      let mockTime = 1000;
      vi.spyOn(performance, 'now').mockImplementation(() => mockTime);

      // Enter btn1: should play hover
      handlePointerOver({ target: btn1 } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(1);

      // Stay/re-enter btn1 without leaving: should NOT play again
      handlePointerOver({ target: btn1 } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(1);

      // Move to btn2 within 20 ms (< 40 ms throttle): should NOT play
      mockTime += 20;
      handlePointerOver({ target: btn2 } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(1);

      // Move to btn1 after > 40 ms: should play
      mockTime += 50;
      handlePointerOver({ target: btn1 } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(2);
    });

    it('does not play hover sound on disabled elements', () => {
      const disabledBtn = document.createElement('button');
      disabledBtn.disabled = true;
      document.body.appendChild(disabledBtn);

      handlePointerOver({ target: disabledBtn } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(0);
    });

    it('does not play hover sound on aria-disabled elements', () => {
      const ariaDisabledLink = document.createElement('a');
      ariaDisabledLink.setAttribute('aria-disabled', 'true');
      ariaDisabledLink.setAttribute('href', '#');
      document.body.appendChild(ariaDisabledLink);

      handlePointerOver({ target: ariaDisabledLink } as unknown as Event);
      expect(fakeCtx.createdOscillators).toHaveLength(0);
    });
  });

  describe('mute', () => {
    it('defaults to sound on (unmuted)', () => {
      expect(getMuted()).toBe(false);
    });

    it('does not play any sound when muted', () => {
      setMuted(true);
      expect(getMuted()).toBe(true);

      const p1 = playSound('hover');
      const p2 = playSound('click');
      const p3 = playSound('confirm');

      expect(p1).toBeNull();
      expect(p2).toBeNull();
      expect(p3).toBeNull();
      expect(fakeCtx.createdOscillators).toHaveLength(0);
    });

    it('resumes playing sounds when unmuted', () => {
      setMuted(true);
      expect(getMuted()).toBe(true);

      toggleMuted();
      expect(getMuted()).toBe(false);

      const p = playSound('click');
      expect(p).not.toBeNull();
      expect(fakeCtx.createdOscillators).toHaveLength(1);
    });

    it('persists mute state to localStorage', () => {
      setMuted(true);
      expect(localStorage.getItem('mtgsim:muted')).toBe('true');

      setMuted(false);
      expect(localStorage.getItem('mtgsim:muted')).toBe('false');
    });

    it('handles localStorage errors gracefully without throwing', () => {
      vi.spyOn(Storage.prototype, 'setItem').mockImplementation(() => {
        throw new Error('QuotaExceeded');
      });
      vi.spyOn(Storage.prototype, 'getItem').mockImplementation(() => {
        throw new Error('SecurityError');
      });

      expect(() => {
        setMuted(true);
      }).not.toThrow();
      expect(() => {
        getMuted();
      }).not.toThrow();
    });
  });

  describe('confirm replaces click', () => {
    it('plays confirm sound on elements with data-sound="confirm" and does not play click', () => {
      const confirmBtn = document.createElement('button');
      confirmBtn.setAttribute('data-sound', 'confirm');
      document.body.appendChild(confirmBtn);

      handleClick({ target: confirmBtn } as unknown as MouseEvent);

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      // Confirm uses sine wave and two rising notes
      expect(fakeCtx.createdOscillators[0]?.type).toBe('sine');
    });

    it('plays confirm sound on elements with data-space-primary', () => {
      const spacePrimaryBtn = document.createElement('button');
      spacePrimaryBtn.setAttribute('data-space-primary', '');
      document.body.appendChild(spacePrimaryBtn);

      handleClick({ target: spacePrimaryBtn } as unknown as MouseEvent);

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      expect(fakeCtx.createdOscillators[0]?.type).toBe('sine');
    });

    it('plays normal click sound on regular buttons', () => {
      const normalBtn = document.createElement('button');
      normalBtn.textContent = 'Regular';
      document.body.appendChild(normalBtn);

      handleClick({ target: normalBtn } as unknown as MouseEvent);

      expect(fakeCtx.createdOscillators).toHaveLength(1);
      // Regular click uses triangle wave
      expect(fakeCtx.createdOscillators[0]?.type).toBe('triangle');
    });

    it('plays no sound on disabled buttons', () => {
      const disabledBtn = document.createElement('button');
      disabledBtn.disabled = true;
      disabledBtn.setAttribute('data-sound', 'confirm');
      document.body.appendChild(disabledBtn);

      handleClick({ target: disabledBtn } as unknown as MouseEvent);

      expect(fakeCtx.createdOscillators).toHaveLength(0);
    });

    it('correctly identifies confirm and disabled elements', () => {
      const div = document.createElement('div');
      div.setAttribute('data-sound', 'confirm');
      const innerSpan = document.createElement('span');
      div.appendChild(innerSpan);

      expect(isConfirmElement(innerSpan)).toBe(true);

      const disabledDiv = document.createElement('div');
      disabledDiv.setAttribute('aria-disabled', 'true');
      const innerBtn = document.createElement('button');
      disabledDiv.appendChild(innerBtn);

      expect(isElementDisabled(innerBtn)).toBe(true);
    });
  });

  describe('user gesture unlock', () => {
    it('resumes suspended audio context on user gesture', () => {
      expect(fakeCtx.state).toBe('suspended');
      handleUserGesture();
      expect(fakeCtx.resume).toHaveBeenCalled();
    });

    it('initializes and cleans up global event listeners', () => {
      const cleanup = initSoundListeners();
      expect(typeof cleanup).toBe('function');
      cleanup();
    });
  });
});
