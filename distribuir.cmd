@echo off
setlocal
pushd "%~dp0" || exit /b 1
rem Evita gravar caminhos pessoais nas mensagens internas do compilador.
cargo --config "target.x86_64-pc-windows-msvc.rustflags=['--remap-path-prefix=%USERPROFILE%=perfil','--remap-path-prefix=%CD%=projeto']" build --release --locked --target-dir target || goto :falha
if not exist "dist" mkdir "dist" || goto :falha
copy /y "target\release\controle-lampada.exe" "dist\controle-lampada.exe" >nul || goto :falha
copy /y "assets\LEIA-ME.txt" "dist\LEIA-ME.txt" >nul || goto :falha
echo Pronto. Abra dist\controle-lampada.exe com dois cliques.
popd
exit /b 0

:falha
echo Falha ao gerar a distribuicao. Confira o Rust, o Windows SDK e se o aplicativo esta fechado.
popd
exit /b 1
