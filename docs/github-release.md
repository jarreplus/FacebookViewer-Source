# Facebook Viewer 1.6.0 · Windows x64

[Windows 64비트 설치 파일 다운로드 · Download installer](https://github.com/jarreplus/FacebookViewer/releases/download/v1.6.0/FacebookViewer-1.6.0-Setup-x64.exe) · [Source v1.6.0](https://github.com/jarreplus/FacebookViewer-Source/tree/v1.6.0)

## 한국어

### 기본 설치와 업데이트

Windows 64비트 설치 파일 FacebookViewer-1.6.0-Setup-x64.exe 하나로 배포합니다. 설치 후 시작 메뉴나 바탕 화면에서 Facebook Viewer를 실행하세요. 업데이트할 때는 뷰어를 닫고 기존 설치를 제거하지 않은 채 새 설치 파일을 실행하세요.

기본 모드에서는 로그인 정보, 설정과 즐겨찾기를 %LOCALAPPDATA%\FacebookViewer\ViewerData에 저장합니다. 이전 포터블 버전에서 옮기려면 뷰어를 닫고 설치 중 데이터 이전 질문에 ‘예’를 선택하세요. ViewerData가 들어 있는 기존 프로그램 폴더를 지정하면 됩니다. 같은 드라이브에서만 이동하며 기존 데이터를 덮어쓰지 않습니다.

### 포터블 모드 사용 방법

1. 뷰어를 종료한 뒤 파일 탐색기 주소창에 %LOCALAPPDATA%\Programs\FacebookViewer를 입력하고 Enter를 누르세요.
2. facebook-viewer.exe 옆에 있는 portable.ini를 메모장으로 여세요. 기본값 no를 지우고 yes 한 줄만 적어 저장하세요. 파일 이름이 portable.ini.txt가 되지 않도록 확인하세요.
3. 뷰어를 다시 실행하세요. 이제 실행 파일 옆 ViewerData에 로그인 정보, 설정, 즐겨찾기와 캐시가 저장됩니다. 진단 로그도 실행 파일 옆에 남습니다.
4. 기본 모드로 돌아가려면 뷰어를 닫고 portable.ini에 no만 적어 저장하거나 파일을 삭제한 뒤 다시 실행하세요.

두 모드 사이에 로그인 정보와 설정은 자동으로 복사되지 않습니다. 포터블 모드에서 처음 실행할 때는 로그인이 필요할 수 있습니다. 스크랩은 두 모드 모두 문서 폴더의 Facebook Viewer\Scrap에 저장됩니다.

설치형 제거는 포터블 데이터를 지우지 않습니다. 제거를 확인하면 뷰어에서 Facebook 로그아웃을 먼저 시도합니다. 소리 출력이 켜져 있으면 로그아웃 효과음이 납니다.
로그아웃을 확인하지 못하면 이 PC의 데이터만 지우고 계속할지 묻습니다. 제거하면 설정, 캐시, 즐겨찾기와 진단 로그도 삭제됩니다. 문서 폴더의 스크랩은 보존됩니다. 필요하지 않으면 Facebook Viewer\Scrap 폴더를 직접 삭제하세요.

## English

The Windows x64 installer is the only download. Run it and open Facebook Viewer from Start. To update, close the viewer and run the new installer without uninstalling. To migrate an old portable profile, select the folder containing ViewerData on the same drive when prompted.

Optional portable mode: Close the viewer. In %LOCALAPPDATA%\Programs\FacebookViewer, open portable.ini beside facebook-viewer.exe. Replace no with yes, save and restart. ViewerData and logs will be stored beside the executable. Set it back to no or remove the file and restart to use the installed profile. Sessions and settings are separate.

Install updates without uninstalling. Uninstall tries to sign out of Facebook first. If verification fails, you can cancel or remove local data only. Saved articles remain in Documents under Facebook Viewer\Scrap. Delete that folder manually if no longer needed.

## 简体中文

仅提供 Windows 64 位安装程序。安装后从开始菜单启动。更新时请关闭程序并直接安装新版，无需卸载。要迁移旧便携版的数据，请按提示选择同一驱动器上包含 ViewerData 的程序文件夹。

可选便携模式：关闭程序，打开 %LOCALAPPDATA%\Programs\FacebookViewer 中的 portable.ini，将 no 改为 yes，保存并重启。ViewerData 和日志将存放在程序旁。改回 no 或删除该文件并重启即可恢复默认模式。两种模式的登录信息和设置相互独立。

请直接安装更新，无需先卸载。卸载时会先尝试退出 Facebook。无法确认时可取消或仅删除本机数据。文档中的 Facebook Viewer\Scrap 将保留。如不需要，请手动删除该文件夹。

## 日本語

配布ファイルは Windows 64 ビット用インストーラーのみです。インストール後はスタートメニューから起動します。更新時はアプリを閉じ、アンインストールせずに新版をインストールしてください。旧版から移行する場合は同じドライブで ViewerData が入っているフォルダーを選びます。

ポータブルモードを使う場合は、アプリを終了し、%LOCALAPPDATA%\Programs\FacebookViewer の portable.ini を開き、no を yes に変更して保存し、再起動します。ViewerData とログは実行ファイルの隣に保存されます。no に戻すかファイルを削除して再起動すると通常モードに戻ります。ログイン情報と設定はモードごとに独立しています。

更新時はアンインストールせず上書きインストールしてください。削除時はまず Facebook からのログアウトを試みます。確認できない場合は中止するか、ローカルデータだけを削除できます。ドキュメントの Facebook Viewer\Scrap は残ります。不要な場合は手動で削除してください。
