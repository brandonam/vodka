import { invoke } from '@tauri-apps/api/core'

// Fork: "VODKA Play.lnk" beside vodka.exe for Playnite and other front-ends.
export type PlayShortcutResult = 'created' | 'updated' | 'removed' | 'absent'

export function createPlayShortcut(): Promise<PlayShortcutResult> {
  return invoke<PlayShortcutResult>('create_play_shortcut')
}

export function removePlayShortcut(): Promise<PlayShortcutResult> {
  return invoke<PlayShortcutResult>('remove_play_shortcut')
}
