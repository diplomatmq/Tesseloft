<img src="core/tesseloft.png" alt="" width="88" align="left">

# Tesseloft

Настраиваемая панель задач и анимированные 3D-питомцы для Windows 10 и 11 x64. Один `Tesseloft.exe` управляет двумя модулями через встроенный локальный магазин.

## Скачать и запустить

1. Войдите в GitHub и откройте [сборки Windows x64](https://github.com/diplomatmq/Tesseloft/actions/workflows/windows.yml?query=branch%3Amain).
2. Выберите последний успешный запуск с зелёной галочкой для ветки `main`. Внизу страницы в разделе **Artifacts** нажмите **Tesseloft-Windows-x64**. Кнопка **Code → Download ZIP** скачивает только исходники.
3. Распакуйте скачанный ZIP целиком. Оставьте папку `catalog` рядом с `Tesseloft.exe`. Запустите приложение. Для работы не нужны Rust и права администратора.
4. Откройте **Магазин**, установите нужные модули и включите их в разделе **Установленные**. Для изменения параметров нажмите **Настроить**.

Это тестовая сборка. Приложение не подписано сертификатом Authenticode. Каталог и пакеты проверяются по тестовым подписям Ed25519. Загружайте приложение и каталог из одного запуска. Если срок хранения артефакта истёк, владелец репозитория может запустить сборку заново.

## Модули

**DockGleam** позволяет закреплять приложения, переключаться между окнами и создавать темы панели. Начните с одной из семи тем. Для панели на всю ширину включите «Резервировать место» и «Заполнить край» в разделе «Экран».

**CursorTails** добавляет к указателю одного из шести питомцев. Выберите персонажа на вкладке «Питомец», настройте размер и скорость. Замену стандартного курсора и сон при бездействии можно включать отдельно.

## Выход и восстановление

Крестик сворачивает приложение в трей. Для завершения работы выберите **Выход** в меню значка Tesseloft. Чтобы вернуть панель Windows, нажмите **Ctrl+Alt+F11** или выберите «Вернуть панель Windows» в настройках DockGleam. Если приложение закрыто, выполните в PowerShell из папки сборки

```powershell
.\Tesseloft.exe --restore-taskbar
```

При обновлении завершите старую версию, распакуйте новую в отдельную папку и откройте её магазин. Технический ID панели остался `glowdock`. Для совместимости с Veyra тестовая версия использует прежний профиль `%LOCALAPPDATA%\Veyra-Test`.

## GitHub Actions

[Windows x64](.github/workflows/windows.yml) запускается при отправке в `main`, при pull request в эту ветку и вручную.

1. В **Settings → Actions → General** разрешите GitHub Actions и действия GitHub `actions/checkout` и `actions/upload-artifact`. Достаточно права чтения содержимого репозитория.
2. Откройте **Actions → Windows x64 → Run workflow**, выберите `main` и подтвердите запуск. Секреты для тестовой сборки не нужны.
3. Дождитесь завершения тестов и упаковки. Готовый архив появится в **Artifacts**. Сборка не создаёт GitHub Release.

[Справка GitHub об артефактах](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/download-workflow-artifacts) · [Настройки Actions](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository)

## Локальная сборка

Понадобятся PowerShell 7, стабильный Rust для `x86_64-pc-windows-msvc`, Visual Studio Build Tools с компонентами C++ и Windows SDK. Из корня проекта выполните

```powershell
cargo test --workspace --locked
./packaging/local.ps1
```

Готовое приложение находится в `dist/Tesseloft/`. Исходники интерфейса находятся в `core/`, модулей в `plugins/`, рендерера в `scene/`. Команда `cargo run --locked --release -p veyra-pack -- icon` заново создаёт значок из векторного описания.
