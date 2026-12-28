Unicode true
RequestExecutionLevel user
!include "MUI2.nsh"
!include "x64.nsh"
!include "nsDialogs.nsh"
!define KEY "Software\Microsoft\Windows\CurrentVersion\Uninstall\FacebookViewer"
Name "Facebook Viewer ${VERSION}"
OutFile "target\FacebookViewer-${VERSION}-Setup-x64.exe"
InstallDir "$LOCALAPPDATA\Programs\FacebookViewer"
SetCompressor /SOLID lzma
VIProductVersion "${VERSION}.0"
VIAddVersionKey "ProductName" "Facebook Viewer"
VIAddVersionKey "FileDescription" "Facebook Viewer Setup"
VIAddVersionKey "FileVersion" "${VERSION}"
VIAddVersionKey "LegalCopyright" "Facebook Viewer contributors (MIT)"
!define MUI_PAGE_CUSTOMFUNCTION_SHOW WelcomeAction
!insertmacro MUI_PAGE_WELCOME
!insertmacro MUI_PAGE_INSTFILES
!insertmacro MUI_PAGE_FINISH
!insertmacro MUI_UNPAGE_INSTFILES
!insertmacro MUI_LANGUAGE "English"
!insertmacro MUI_LANGUAGE "Korean"
!insertmacro MUI_LANGUAGE "SimpChinese"
!insertmacro MUI_LANGUAGE "Japanese"
LangString UpdateButton ${LANG_ENGLISH} "Update"
LangString UpdateButton ${LANG_KOREAN} "업데이트"
LangString UpdateButton ${LANG_SIMPCHINESE} "更新"
LangString UpdateButton ${LANG_JAPANESE} "アップデート"
LangString UpdateText ${LANG_ENGLISH} "Facebook Viewer is already installed. Choose Update to install version ${VERSION} and keep your settings, favorites and custom sounds."
LangString UpdateText ${LANG_KOREAN} "Facebook Viewer가 이미 설치되어 있습니다. 업데이트를 선택하면 설정과 즐겨찾기, 기존 효과음을 유지하면서 ${VERSION} 버전을 설치합니다."
LangString UpdateText ${LANG_SIMPCHINESE} "已安装 Facebook Viewer。选择更新即可安装 ${VERSION} 版，并保留设置、收藏夹和自定义音效。"
LangString UpdateText ${LANG_JAPANESE} "Facebook Viewer はインストール済みです。アップデートを選ぶと、設定、お気に入り、変更した効果音を保持して ${VERSION} をインストールします。"

Var IsUpdate
Function WelcomeAction
  StrCmp $IsUpdate 1 0 done
  GetDlgItem $0 $HWNDPARENT 1
  ${NSD_SetText} $0 "$(UpdateButton)"
  ${NSD_SetText} $mui.WelcomePage.Text "$(UpdateText)"
  done:
FunctionEnd
LangString CloseApp ${LANG_ENGLISH} "Close Facebook Viewer and try again. If files are missing, reinstall first."
LangString CloseApp ${LANG_KOREAN} "Facebook Viewer를 닫고 다시 시도하세요. 프로그램 파일이 없으면 먼저 재설치하세요."
LangString CloseApp ${LANG_SIMPCHINESE} "请关闭查看器后重试。文件缺失时请先重新安装。"
LangString CloseApp ${LANG_JAPANESE} "ビューアーを閉じて再試行してください。ファイルがない場合は再インストールしてください。"
LangString Import ${LANG_ENGLISH} "Move your portable session, settings and favorites? Close the old app and select its folder containing ViewerData on the same drive. Choose No for a new profile."
LangString Import ${LANG_KOREAN} "포터블 버전의 로그인 정보, 설정과 즐겨찾기를 옮길까요? 이전 앱을 닫고 같은 드라이브에서 ViewerData가 들어 있는 기존 프로그램 폴더를 선택하세요. 처음 사용하면 아니요를 누르세요."
LangString Import ${LANG_SIMPCHINESE} "要移动便携版登录信息、设置和收藏夹吗？关闭旧版，选择同一驱动器上含 ViewerData 的程序文件夹。新用户请选择否。"
LangString Import ${LANG_JAPANESE} "ポータブル版のログイン情報、設定、お気に入りを移しますか？旧版を閉じ、同じドライブで ViewerData があるフォルダーを選びます。初回は「いいえ」を選びます。"
LangString Logout ${LANG_ENGLISH} "Signing out of Facebook…"
LangString Logout ${LANG_KOREAN} "Facebook 로그아웃을 확인하는 중입니다."
LangString Logout ${LANG_SIMPCHINESE} "正在退出 Facebook…"
LangString Logout ${LANG_JAPANESE} "Facebook からログアウトしています。"

LangString Saved ${LANG_ENGLISH} "Facebook Viewer has been removed. Saved articles in Documents were kept. If you no longer need them, delete this folder yourself.$\r$\n$DOCUMENTS\Facebook Viewer\Scrap"
LangString Saved ${LANG_KOREAN} "Facebook Viewer 제거가 완료되었습니다. 문서 폴더의 스크랩은 보존되었습니다. 필요하지 않으면 다음 폴더를 직접 삭제해 주세요.$\r$\n$DOCUMENTS\Facebook Viewer\Scrap"
LangString Saved ${LANG_SIMPCHINESE} "Facebook Viewer 已卸载。文档中的摘录已保留。如不再需要，请手动删除以下文件夹。$\r$\n$DOCUMENTS\Facebook Viewer\Scrap"
LangString Saved ${LANG_JAPANESE} "Facebook Viewer のアンインストールが完了しました。ドキュメントに保存した記事は残っています。不要な場合は次のフォルダーを手動で削除してください。$\r$\n$DOCUMENTS\Facebook Viewer\Scrap"

Function un.onUninstSuccess
  MessageBox MB_OK|MB_ICONINFORMATION "$(Saved)"
FunctionEnd

Function .onInit
  ${IfNot} ${RunningX64}
    MessageBox MB_OK "Windows x64 required." /SD IDOK
    Abort
  ${EndIf}
  StrCpy $INSTDIR "$LOCALAPPDATA\Programs\FacebookViewer"
  ; Detect the existing installation before extracting any files.
  StrCpy $IsUpdate 0
  IfFileExists "$INSTDIR\facebook-viewer.exe" 0 +2
    StrCpy $IsUpdate 1
  SetRegView 64
  System::Call 'kernel32::OpenMutexW(i 0x100000,i 0,w "Local\FacebookViewer.Session")p.r0'
  ${If} $0 != 0
    MessageBox MB_OK "$(CloseApp)" /SD IDOK
    Abort
  ${EndIf}
FunctionEnd

Section
  !include "target\install-files.nsh"
  SetOutPath "$INSTDIR"
  ; Keep an existing profile choice across in-place upgrades.
  IfFileExists "$INSTDIR\portable.ini" keepMode
    FileOpen $0 "$INSTDIR\portable.ini" w
    FileWrite $0 "no$\r$\n"
    FileClose $0
  keepMode:
  WriteUninstaller "$INSTDIR\Uninstall.exe"
  WriteRegStr HKCU "${KEY}" "DisplayName" "Facebook Viewer"
  WriteRegStr HKCU "${KEY}" "DisplayVersion" "${VERSION}"
  WriteRegStr HKCU "${KEY}" "DisplayIcon" "$INSTDIR\facebook-viewer.exe"
  WriteRegStr HKCU "${KEY}" "InstallLocation" "$INSTDIR"
  WriteRegStr HKCU "${KEY}" "UninstallString" '"$INSTDIR\Uninstall.exe"'
  WriteRegDWORD HKCU "${KEY}" "NoModify" 1
  WriteRegDWORD HKCU "${KEY}" "NoRepair" 1
  CreateShortcut "$SMPROGRAMS\Facebook Viewer.lnk" "$INSTDIR\facebook-viewer.exe"
  CreateShortcut "$DESKTOP\Facebook Viewer.lnk" "$INSTDIR\facebook-viewer.exe"
  IfFileExists "$LOCALAPPDATA\FacebookViewer\ViewerData\." done
  IfSilent done
  migrate:
    MessageBox MB_YESNO|MB_DEFBUTTON2 "$(Import)" IDNO done
    nsDialogs::SelectFolderDialog "$(Import)" "$EXEDIR"
    Pop $0
    StrCmp $0 error migrate
    ClearErrors
    ExecWait '"$INSTDIR\facebook-viewer.exe" --migrate-from "$0\."' $1
    IfErrors migrate
    StrCmp $1 0 done migrate
  done:
SectionEnd

Function .onInstSuccess
  IfSilent done
  StrCmp $IsUpdate 1 0 done
  IfFileExists "$INSTDIR\04 릴리스 노트.txt" 0 done
  Exec '"$SYSDIR\notepad.exe" "$INSTDIR\04 릴리스 노트.txt"'
  done:
FunctionEnd

Function un.onInit
  SetRegView 64
  StrCmp $INSTDIR "$LOCALAPPDATA\Programs\FacebookViewer" +2
    Abort
  System::Call 'kernel32::CreateMutexW(p 0,i 0,w "Local\FacebookViewer.Uninstall")p.r0 ?e'
  Pop $1
  StrCmp $0 0 fail
  StrCmp $1 183 fail
  ClearErrors
  ExecWait '"$INSTDIR\facebook-viewer.exe" --confirm-removal' $0
  IfErrors fail
  StrCmp $0 0 ok
  StrCmp $0 2 cancel
  fail:
    MessageBox MB_OK|MB_ICONSTOP "$(CloseApp)"
  cancel:
    Abort
  ok:
FunctionEnd

Section "Uninstall"
  DetailPrint "$(Logout)"
  ClearErrors
  ExecWait '"$INSTDIR\facebook-viewer.exe" --logout-only' $0
  IfErrors failed
  StrCmp $0 0 confirmed
  StrCmp $0 3 unconfirmed failed
  unconfirmed:
    ExecWait '"$INSTDIR\facebook-viewer.exe" --remove-local-data --unconfirmed' $0
    Goto check
  confirmed:
    ExecWait '"$INSTDIR\facebook-viewer.exe" --remove-local-data' $0
  check:
    IfErrors failed
    StrCmp $0 0 cleanup
    StrCmp $0 2 cancel failed
  failed:
    MessageBox MB_OK|MB_ICONSTOP "$(CloseApp)"
  cancel:
    SetErrorLevel 1
    Abort
  cleanup:
    ClearErrors
    !include "target\uninstall-files.nsh"
    IfErrors failed
    Delete "$SMPROGRAMS\Facebook Viewer.lnk"
    Delete "$DESKTOP\Facebook Viewer.lnk"
    IfErrors failed
    Delete "$INSTDIR\portable.ini"
    Delete "$INSTDIR\Uninstall.exe"
    IfErrors failed
    DeleteRegKey HKCU "${KEY}"
    RMDir "$INSTDIR"
SectionEnd
