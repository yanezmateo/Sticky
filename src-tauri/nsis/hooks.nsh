!macro NSIS_HOOK_POSTINSTALL
  DetailPrint "Comprobando e instalando componentes necesarios (ViGEmBus e HidHide)..."
  nsExec::ExecToLog 'powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File "$INSTDIR\scripts\install-deps.ps1" -SkipWebView2 -NonInteractive'
  Pop $0
  ${If} $0 == 0
    DetailPrint "Componentes listos."
  ${ElseIf} $0 == 3010
    DetailPrint "Componentes instalados. Se recomienda reiniciar Windows para completar la activacion."
  ${Else}
    DetailPrint "Aviso: no se pudieron instalar automaticamente los drivers opcionales (codigo $0). Puedes instalarlos desde Sticky o con instalar-dependencias.bat."
  ${EndIf}
!macroend
