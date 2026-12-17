@echo off
rem Linker wrapper for HarmonyOS x86_64 cross builds (emulator / previewer).
rem NDK root comes from OHOS_NDK, falling back to the default DevEco install path.
if "%OHOS_NDK%"=="" set "OHOS_NDK=D:\Program Files\Huawei\DevEco Studio\sdk\default\openharmony\native"
set "CLANG=%OHOS_NDK%\llvm\bin\clang.exe"
if not exist "%CLANG%" goto :missing
"%CLANG%" --target=x86_64-unknown-linux-ohos --sysroot="%OHOS_NDK%\sysroot" %*
exit /b %ERRORLEVEL%

:missing
echo [ohos-clang] clang.exe not found. Set OHOS_NDK to the ...\openharmony\native directory. 1>&2
exit /b 1