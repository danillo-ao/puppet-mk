; The installer only closes puppet-mk.exe. A running puppet-mkd.exe would keep its file locked
; and fail the update (spec 6), so stop it first and start the new one if it was running.
Var PuppetMkdWasRunning

!macro NSIS_HOOK_PREINSTALL
  nsExec::Exec 'taskkill /F /IM puppet-mkd.exe'
  Pop $PuppetMkdWasRunning ; 0 = it was running and is now stopped
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ${If} $PuppetMkdWasRunning == 0
    Exec '"$INSTDIR\puppet-mkd.exe"'
  ${EndIf}
!macroend
