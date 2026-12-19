@echo off
chcp 65001 >nul
cd /d "%~dp0.."
echo 打包中（标准单文件：运行时解压到 %%TEMP%%）...
py -3.14 -m PyInstaller v3\AppTimer-onefile-std.spec --noconfirm --distpath v3\dist --workpath v3\build
if errorlevel 1 (
  echo 打包失败
  pause
  exit /b 1
)
echo.
echo 产物：v3\dist\AppTimer.exe（单文件，约 31 MB）
echo 验证方式：拷进虚拟机 / 自己双击（不要用脚本启动，沙箱进程跑不了单文件版）
pause
