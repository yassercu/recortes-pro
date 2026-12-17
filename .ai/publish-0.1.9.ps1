$ErrorActionPreference = 'Continue'
$repo = 'C:\Users\yconf\Desktop\Proyectos\recortes-pro'
$log = Join-Path $repo '.ai\release-0.1.9.log'
"=== start $(Get-Date) ===" | Out-File $log -Encoding utf8
"=== git status ===" | Out-File $log -Append
git -C $repo status --porcelain | Out-File $log -Append
"=== git diff --stat ===" | Out-File $log -Append
git -C $repo diff --stat | Out-File $log -Append
"=== git log ===" | Out-File $log -Append
git -C $repo log --oneline -3 | Out-File $log -Append

git -C $repo add -A 2>&1 | Out-File $log -Append
git -C $repo commit -m "release 0.1.9: sin navegadores, Acerca de (yacodev), Impr Pant automatico" -m "Retira extension/deep-link; ventana Acerca de; creador yacodev; Impr Pant desactiva y restaura la tecla de Windows; boton Desenfocar suave en la barra; artefactos 0.1.9." 2>&1 | Out-File $log -Append
"commit_exit=$LASTEXITCODE" | Out-File $log -Append
git -C $repo push origin main 2>&1 | Out-File $log -Append
"push_exit=$LASTEXITCODE" | Out-File $log -Append

$tmpInst = Join-Path $env:TEMP 'guino_0.1.9_x64-setup.exe'
Copy-Item -LiteralPath (Join-Path $repo 'release\guiño_0.1.9_x64-setup.exe') -Destination $tmpInst -Force
$zip = Join-Path $repo 'release\Guino-Portable_0.1.9_x64.zip'
"=== gh release create ===" | Out-File $log -Append
gh release create v0.1.9 $tmpInst $zip --repo yassercu/recortes-pro --title 'guiño 0.1.9' --notes-file (Join-Path $repo '.ai\release-0.1.9-notes.md') --latest 2>&1 | Out-File $log -Append
"gh_create_exit=$LASTEXITCODE" | Out-File $log -Append
"=== gh release view ===" | Out-File $log -Append
gh release view v0.1.9 --repo yassercu/recortes-pro --json tagName,name,isPrerelease,assets,url 2>&1 | Out-File $log -Append
"=== verify download ===" | Out-File $log -Append
$dl = Join-Path $repo '.ai\release-dl'
Remove-Item $dl -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $dl -Force | Out-Null
gh release download v0.1.9 --repo yassercu/recortes-pro --dir $dl --clobber 2>&1 | Out-File $log -Append
Get-ChildItem $dl -File -ErrorAction SilentlyContinue | ForEach-Object { $_.Name + ' ' + $_.Length + ' ' + (Get-FileHash $_.FullName -Algorithm SHA256).Hash } | Out-File $log -Append
"=== DONE $(Get-Date) ===" | Out-File $log -Append
