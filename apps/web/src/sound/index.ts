export {
  getAudioContext,
  setAudioContextForTesting,
  resumeAudioContext,
  generateVariation,
  synthesizeSound,
  type SoundKind,
  type SoundVariation,
  type SoundParams,
} from './audio';

export {
  getMuted,
  setMuted,
  toggleMuted,
  subscribeMute,
  playSound,
  initSoundListeners,
  isElementDisabled,
  isConfirmElement,
  handleClick,
  handleUserGesture,
  resetSoundManagerStateForTesting,
} from './soundManager';
