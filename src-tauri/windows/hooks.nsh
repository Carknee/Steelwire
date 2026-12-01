; Tauri NSIS hooks.

; After installing or updating, tell Explorer the icon set changed so the desktop shortcut, Start menu entry and taskbar
; pin show the current logo instead of a cached older one.
!macro NSIS_HOOK_POSTINSTALL
  System::Call 'shell32::SHChangeNotify(i 0x08000000, i 0, p 0, p 0)'
!macroend
