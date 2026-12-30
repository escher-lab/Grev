; What Grev's installer does besides what Tauri's own script does. Tauri puts these in at their
; places: see `installerHooks` in `tauri.installer.conf.json`.

; Grev has been removed. This runs in an update as well, where nothing here is to happen.
!macro NSIS_HOOK_POSTUNINSTALL
  ${If} $UpdateMode <> 1
    ; Documents are read in an app container, which Windows keeps in a list until it is told that
    ; the app is gone. The name is `grev_reader`'s.
    System::Call 'userenv::DeleteAppContainerProfile(w "io.github.escher-lab.grev.reader") i .r0'

    ; The key for fetching prices is among Grev's settings, though Windows keeps it. The name is
    ; `grev_fetch`'s. A test in `lib.rs` keeps both as they are there.
    ${If} $DeleteAppDataCheckboxState = 1
      System::Call 'advapi32::CredDeleteW(w "EODHD price key.Grev", i 1, i 0) i .r0'
    ${EndIf}
  ${EndIf}
!macroend
