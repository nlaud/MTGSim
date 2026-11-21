export type SoundKind = 'hover' | 'click' | 'confirm';

export interface SoundVariation {
  pitchFactor: number;
  volumeFactor: number;
  lengthFactor: number;
  cutoffFactor: number;
}

export interface SoundParams {
  kind: SoundKind;
  variation: SoundVariation;
  duration: number;
  volume: number;
  filterCutoff: number;
  pitches: number[];
}

let audioContext: AudioContext | null = null;
const lastVariations = new Map<SoundKind, SoundVariation>();

/** Returns the shared AudioContext, creating it lazily on first access. */
export function getAudioContext(): AudioContext | null {
  if (!audioContext) {
    try {
      audioContext = new window.AudioContext();
    } catch {
      audioContext = null;
    }
  }
  return audioContext;
}

/** Injects an AudioContext for unit tests. */
export function setAudioContextForTesting(ctx: AudioContext | null): void {
  audioContext = ctx;
}

/** Resumes the AudioContext if it is suspended. */
export function resumeAudioContext(): void {
  const ctx = getAudioContext();
  if (ctx?.state === 'suspended') {
    void ctx.resume().catch(() => undefined);
  }
}

/** Resets variation history, for unit tests. */
export function resetVariationsForTesting(): void {
  lastVariations.clear();
}

/**
 * Generates random variations: pitch (about +-5%), volume (+-10%), length (+-10%),
 * and filter cutoff (+-10%).
 * Guarantees that the same values never repeat twice in a row.
 */
export function generateVariation(kind: SoundKind): SoundVariation {
  const last = lastVariations.get(kind);
  let v: SoundVariation;
  do {
    const pitchFactor = 0.95 + Math.random() * 0.1;
    const volumeFactor = 0.9 + Math.random() * 0.2;
    const lengthFactor = 0.9 + Math.random() * 0.2;
    const cutoffFactor = 0.9 + Math.random() * 0.2;
    v = { pitchFactor, volumeFactor, lengthFactor, cutoffFactor };
  } while (
    last &&
    Math.abs(v.pitchFactor - last.pitchFactor) < 0.001 &&
    Math.abs(v.volumeFactor - last.volumeFactor) < 0.001 &&
    Math.abs(v.lengthFactor - last.lengthFactor) < 0.001 &&
    Math.abs(v.cutoffFactor - last.cutoffFactor) < 0.001
  );
  lastVariations.set(kind, v);
  return v;
}

/**
 * Synthesizes a soft, short sound using the Web Audio API.
 * - Hover: quiet tick, ~25 ms, high pitch, sine wave.
 * - Click: short blip, ~50 ms, small pitch drop, triangle wave.
 * - Confirm: two rising notes, ~180 ms, sine wave.
 */
export function synthesizeSound(ctx: AudioContext, kind: SoundKind): SoundParams | null {
  try {
    const variation = generateVariation(kind);
    const t0 = ctx.currentTime;

    const osc = ctx.createOscillator();
    const filter = ctx.createBiquadFilter();
    const gain = ctx.createGain();

    filter.type = 'lowpass';

    osc.connect(filter);
    filter.connect(gain);
    gain.connect(ctx.destination);

    let duration: number;
    let volume: number;
    let filterCutoff: number;
    const pitches: number[] = [];

    if (kind === 'hover') {
      // Hover: very quiet tick, about 25 ms, high pitch, sine wave
      duration = 0.025 * variation.lengthFactor;
      volume = 0.04 * variation.volumeFactor;
      filterCutoff = 3500 * variation.cutoffFactor;
      const pitch = 1200 * variation.pitchFactor;
      pitches.push(pitch);

      osc.type = 'sine';
      osc.frequency.setValueAtTime(pitch, t0);

      filter.frequency.setValueAtTime(filterCutoff, t0);

      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.linearRampToValueAtTime(volume, t0 + 0.002);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + duration);
    } else if (kind === 'click') {
      // Click: short blip, about 50 ms, small pitch drop, triangle wave
      duration = 0.05 * variation.lengthFactor;
      volume = 0.08 * variation.volumeFactor;
      filterCutoff = 2500 * variation.cutoffFactor;
      const startPitch = 480 * variation.pitchFactor;
      const endPitch = 360 * variation.pitchFactor;
      pitches.push(startPitch, endPitch);

      osc.type = 'triangle';
      osc.frequency.setValueAtTime(startPitch, t0);
      osc.frequency.exponentialRampToValueAtTime(endPitch, t0 + duration);

      filter.frequency.setValueAtTime(filterCutoff, t0);

      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.linearRampToValueAtTime(volume, t0 + 0.003);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + duration);
    } else {
      // Confirm: two rising notes, about 180 ms, sine wave
      duration = 0.18 * variation.lengthFactor;
      volume = 0.1 * variation.volumeFactor;
      filterCutoff = 3200 * variation.cutoffFactor;
      const note1Pitch = 523.25 * variation.pitchFactor;
      const note2Pitch = 659.25 * variation.pitchFactor;
      pitches.push(note1Pitch, note2Pitch);

      const note1Duration = duration * 0.45;

      osc.type = 'sine';
      osc.frequency.setValueAtTime(note1Pitch, t0);
      osc.frequency.setValueAtTime(note2Pitch, t0 + note1Duration);

      filter.frequency.setValueAtTime(filterCutoff, t0);

      gain.gain.setValueAtTime(0.0001, t0);
      gain.gain.linearRampToValueAtTime(volume * 0.85, t0 + 0.003);
      gain.gain.linearRampToValueAtTime(volume * 0.35, t0 + note1Duration - 0.005);
      gain.gain.setValueAtTime(volume * 0.35, t0 + note1Duration);
      gain.gain.linearRampToValueAtTime(volume, t0 + note1Duration + 0.003);
      gain.gain.exponentialRampToValueAtTime(0.0001, t0 + duration);
    }

    osc.onended = () => {
      try {
        osc.disconnect();
        filter.disconnect();
        gain.disconnect();
      } catch {
        // Ignore disconnect errors
      }
    };

    osc.start(t0);
    osc.stop(t0 + duration);

    return {
      kind,
      variation,
      duration,
      volume,
      filterCutoff,
      pitches,
    };
  } catch {
    return null;
  }
}
