; The app registers the browser native-messaging host in HKCU when the user turns on the browser
; integration (src/integration.rs). Uninstalling must switch it off, or browsers keep pointing at
; a deleted file.
!macro NSIS_HOOK_POSTUNINSTALL
  DeleteRegKey HKCU "Software\Google\Chrome\NativeMessagingHosts\dev.oxkey.browser"
  DeleteRegKey HKCU "Software\Chromium\NativeMessagingHosts\dev.oxkey.browser"
  DeleteRegKey HKCU "Software\BraveSoftware\Brave-Browser\NativeMessagingHosts\dev.oxkey.browser"
  DeleteRegKey HKCU "Software\Microsoft\Edge\NativeMessagingHosts\dev.oxkey.browser"
  DeleteRegKey HKCU "Software\Mozilla\NativeMessagingHosts\dev.oxkey.browser"
!macroend
