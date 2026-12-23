import {create} from 'zustand';

export interface SecretState {
  hasOpenAI: boolean;
  hasDeepSeek: boolean;
  hasYouTube: boolean;
  hasFal: boolean;
  hasElevenLabs: boolean;
}

interface SettingsStore {
  secrets: SecretState;
  setSecrets: (secrets: SecretState) => void;
}

export const useSettingsStore = create<SettingsStore>((set) => ({
  secrets: {
    hasOpenAI: false,
    hasDeepSeek: false,
    hasYouTube: false,
    hasFal: false,
    hasElevenLabs: false,
  },

  setSecrets: (secrets) => set({secrets}),
}));
