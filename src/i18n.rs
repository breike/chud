//! UI translations.
//!
//! The Russian text is the canonical key: `tr(Lang::Ru, "…")` returns the key
//! itself, every other language looks the key up in `TABLE`. Templates that
//! contain `{name}` placeholders go through `tf`, which substitutes the
//! arguments after translation. A key missing from the table falls back to the
//! Russian text, so the UI stays usable while translations are added.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    Ru,
    En,
    De,
    Es,
    Fr,
    Zh,
}

/// All supported languages, in the order the picker lists them.
pub const LANGS: &[Lang] = &[Lang::Ru, Lang::En, Lang::De, Lang::Es, Lang::Fr, Lang::Zh];

impl Lang {
    pub fn code(self) -> &'static str {
        match self {
            Lang::Ru => "ru",
            Lang::En => "en",
            Lang::De => "de",
            Lang::Es => "es",
            Lang::Fr => "fr",
            Lang::Zh => "zh",
        }
    }
    /// Name written in the language itself.
    pub fn native(self) -> &'static str {
        match self {
            Lang::Ru => "Русский",
            Lang::En => "English",
            Lang::De => "Deutsch",
            Lang::Es => "Español",
            Lang::Fr => "Français",
            Lang::Zh => "中文",
        }
    }
    /// English name, shown next to the native one in the picker.
    /// Flag emoji shown next to the language in the picker.
    pub fn flag(self) -> &'static str {
        match self {
            Lang::Ru => "🇷🇺",
            Lang::En => "🇬🇧",
            Lang::De => "🇩🇪",
            Lang::Es => "🇪🇸",
            Lang::Fr => "🇫🇷",
            Lang::Zh => "🇨🇳",
        }
    }

    pub fn english(self) -> &'static str {
        match self {
            Lang::Ru => "Russian",
            Lang::En => "English",
            Lang::De => "German",
            Lang::Es => "Spanish",
            Lang::Fr => "French",
            Lang::Zh => "Chinese",
        }
    }
    fn col(self) -> usize {
        match self {
            Lang::Ru => 0,
            Lang::En => 1,
            Lang::De => 2,
            Lang::Es => 3,
            Lang::Fr => 4,
            Lang::Zh => 5,
        }
    }
    /// Accept a language code (`en`), a locale (`en_US.UTF-8`) or a native /
    /// English name (`English`, `Deutsch`); case-insensitive.
    pub fn parse(s: &str) -> Option<Lang> {
        let low = s.trim().to_lowercase();
        if low.is_empty() {
            return None;
        }
        let base = low.split(['_', '-', '.']).next().unwrap_or("");
        for l in LANGS {
            if l.code() == base
                || l.native().to_lowercase() == low
                || l.english().to_lowercase() == low
            {
                return Some(*l);
            }
        }
        None
    }
    pub fn index(self) -> usize {
        LANGS.iter().position(|l| *l == self).unwrap_or(0)
    }
    pub fn from_index(i: usize) -> Lang {
        LANGS.get(i).copied().unwrap_or(Lang::Ru)
    }
}

/// `(russian key, [english, german, spanish, french, chinese])`
type Row = (&'static str, [&'static str; 5]);

static TABLE: &[Row] = &[
    // ---- settings descriptions ----
    (
        "сайт, борды которого читаются сейчас; Enter открывает его сразу, без экрана сайтов. Сам список сайтов (адреса, движок, прокси, куки) задаётся в config.json в разделе sites",
        [
            "the site whose boards are shown now; Enter switches to it directly, skipping the sites screen. The site list itself (addresses, engine, proxy, cookies) is set in config.json under sites",
            "die Seite, deren Boards gerade angezeigt werden; Enter wechselt direkt dorthin, ohne den Seiten-Bildschirm. Die Seitenliste (Adressen, Engine, Proxy, Cookies) steht in config.json unter sites",
            "el sitio cuyos tableros se muestran ahora; Enter cambia a él directamente, sin pasar por la pantalla de sitios. La lista de sitios (direcciones, motor, proxy, cookies) está en config.json en la sección sites",
            "le site dont les boards sont affichés ; Entrée y bascule directement, sans passer par l'écran des sites. La liste des sites (adresses, moteur, proxy, cookies) est dans config.json, section sites",
            "当前浏览的站点；按 Enter 直接切换过去，跳过站点列表页。站点清单（地址、引擎、代理、Cookie）在 config.json 的 sites 段中设置",
        ],
    ),
    (
        "палитра интерфейса; Enter открывает список всех тем с образцами цветов и живым предпросмотром, применится по Enter, отменится по Esc",
        [
            "the interface palette; Enter opens the list of all themes with colour swatches and a live preview; Enter applies, Esc cancels",
            "die Farbpalette der Oberfläche; Enter öffnet die Liste aller Themes mit Farbmustern und Live-Vorschau; Enter übernimmt, Esc bricht ab",
            "la paleta de la interfaz; Enter abre la lista de todos los temas con muestras de color y vista previa en vivo; Enter aplica, Esc cancela",
            "la palette de l'interface ; Entrée ouvre la liste de tous les thèmes avec des pastilles de couleur et un aperçu en direct ; Entrée applique, Échap annule",
            "界面配色；按 Enter 打开全部主题列表，带色块和实时预览；Enter 应用，Esc 取消",
        ],
    ),
    (
        "шрифт интерфейса; Enter открывает список всех моноширинных шрифтов системы с живым предпросмотром (список строится заново из fontconfig), применится по Enter, отменится по Esc",
        [
            "the interface font; Enter opens the list of all monospace fonts on the system with a live preview (the list is rebuilt from fontconfig), Enter applies, Esc cancels",
            "die Schrift der Oberfläche; Enter öffnet die Liste aller Monospace-Schriften des Systems mit Live-Vorschau (die Liste wird jedes Mal neu aus fontconfig erstellt), Enter übernimmt, Esc bricht ab",
            "la fuente de la interfaz; Enter abre la lista de todas las fuentes monoespaciadas del sistema con vista previa en vivo (la lista se reconstruye desde fontconfig), Enter aplica, Esc cancela",
            "la police de l'interface ; Entrée ouvre la liste de toutes les polices à chasse fixe du système avec un aperçu en direct (la liste est reconstruite depuis fontconfig), Entrée applique, Échap annule",
            "界面字体；按 Enter 打开系统全部等宽字体列表并实时预览（每次打开都从 fontconfig 重新扫描）；Enter 应用，Esc 取消",
        ],
    ),
    (
        "язык интерфейса; Enter открывает список языков с живым предпросмотром, применяется по Enter и сохраняется в config.json (lang)",
        [
            "the interface language; Enter opens the language list with a live preview, Enter applies and saves it to config.json (lang)",
            "die Sprache der Oberfläche; Enter öffnet die Sprachliste mit Live-Vorschau, Enter übernimmt und speichert sie in config.json (lang)",
            "el idioma de la interfaz; Enter abre la lista de idiomas con vista previa en vivo, Enter aplica y lo guarda en config.json (lang)",
            "la langue de l'interface ; Entrée ouvre la liste des langues avec un aperçu en direct, Entrée applique et l'enregistre dans config.json (lang)",
            "界面语言；按 Enter 打开语言列表并实时预览，Enter 应用并写入 config.json（lang）",
        ],
    ),
    (
        "адрес прокси, через который читалка ходит в сеть: socks5h://127.0.0.1:9050 (Tor) или http://host:port. Нужен для сайтов, закрытых от прямого доступа — 4chan, endchan, kohlchan, leftypol через Tor; пусто — напрямую",
        [
            "proxy URL the reader uses for network access: socks5h://127.0.0.1:9050 (Tor) or http://host:port. Needed for sites that are not directly reachable — 4chan, endchan, kohlchan, leftypol via Tor; empty = direct",
            "Proxy-Adresse, über die der Reader ins Netz geht: socks5h://127.0.0.1:9050 (Tor) oder http://host:port. Nötig für Seiten ohne Direktzugriff — 4chan, endchan, kohlchan, leftypol über Tor; leer = direkt",
            "dirección del proxy que usa el lector para la red: socks5h://127.0.0.1:9050 (Tor) o http://host:port. Necesario para sitios sin acceso directo — 4chan, endchan, kohlchan, leftypol vía Tor; vacío = directo",
            "adresse du proxy utilisé par le lecteur : socks5h://127.0.0.1:9050 (Tor) ou http://host:port. Nécessaire pour les sites inaccessibles en direct — 4chan, endchan, kohlchan, leftypol via Tor ; vide = direct",
            "阅读器访问网络所用的代理地址：socks5h://127.0.0.1:9050（Tor）或 http://host:port。用于无法直连的站点——4chan、endchan、kohlchan、leftypol 需经 Tor；留空表示直连",
        ],
    ),
    (
        "on — весь трафик идёт через proxy (когда напрямую не работает ничего); off — прокси только для сайтов из proxy_sites и тех, у кого в sites.*.need_proxy стоит true",
        [
            "on — all traffic goes through proxy (when nothing works directly); off — the proxy is used only for sites listed in proxy_sites and those with need_proxy set to true in sites.*",
            "on — der gesamte Verkehr läuft über proxy (wenn direkt nichts geht); off — Proxy nur für Seiten aus proxy_sites und solche mit need_proxy = true in sites.*",
            "on — todo el tráfico pasa por proxy (cuando nada funciona en directo); off — el proxy solo se usa para los sitios de proxy_sites y los que tienen need_proxy en true en sites.*",
            "on — tout le trafic passe par proxy (quand rien ne marche en direct) ; off — le proxy ne sert qu'aux sites de proxy_sites et à ceux dont need_proxy vaut true dans sites.*",
            "on — 所有流量都走代理（直连完全不通时用）；off — 只有 proxy_sites 中的站点以及 sites.* 里 need_proxy 为 true 的站点走代理",
        ],
    ),
    (
        "сайты через запятую (dvach,4chan), которым нужен прокси дополнительно к флагу need_proxy из config.json; пусто или none — очистить список",
        [
            "comma-separated sites (dvach,4chan) that should use the proxy in addition to the need_proxy flag from config.json; empty or none clears the list",
            "kommagetrennte Seiten (dvach,4chan), die zusätzlich zum Flag need_proxy aus config.json über den Proxy gehen sollen; leer oder none leert die Liste",
            "sitios separados por comas (dvach,4chan) que deben usar el proxy además de la marca need_proxy de config.json; vacío o none borra la lista",
            "sites séparés par des virgules (dvach,4chan) qui doivent passer par le proxy en plus du drapeau need_proxy de config.json ; vide ou none vide la liste",
            "用逗号分隔的站点（dvach,4chan），除 config.json 中的 need_proxy 标志外也走代理；留空或填 none 清空列表",
        ],
    ),
    (
        "каталог профиля Firefox, из которого берутся куки (cookies.sqlite) — прежде всего cf_clearance для сайтов за Cloudflare (leftypol). Куки читаются на каждый запрос, так что после входа на сайт в Firefox достаточно перезапроса (r), перезапуск не нужен",
        [
            "Firefox profile directory to read cookies (cookies.sqlite) from — mainly cf_clearance for Cloudflare-protected sites (leftypol). Cookies are re-read on every request, so after visiting a site in Firefox just refresh (r), no restart needed",
            "Firefox-Profilverzeichnis, aus dem die Cookies (cookies.sqlite) gelesen werden — vor allem cf_clearance für Cloudflare-Seiten (leftypol). Cookies werden bei jeder Anfrage neu gelesen, nach einem Besuch in Firefox genügt also r, kein Neustart nötig",
            "directorio del perfil de Firefox del que se leen las cookies (cookies.sqlite) — sobre todo cf_clearance para sitios tras Cloudflare (leftypol). Las cookies se releen en cada petición, así que tras visitar el sitio en Firefox basta con r, sin reiniciar",
            "répertoire du profil Firefox d'où sont lus les cookies (cookies.sqlite) — surtout cf_clearance pour les sites derrière Cloudflare (leftypol). Les cookies sont relus à chaque requête : après une visite dans Firefox, un simple r suffit, sans redémarrer",
            "从中读取 Cookie（cookies.sqlite）的 Firefox 配置目录——主要是 Cloudflare 站点（leftypol）所需的 cf_clearance。每次请求都会重新读取 Cookie，所以在 Firefox 里访问过站点后按 r 刷新即可，无需重启",
        ],
    ),
    (
        "каким браузером представляется читалка. Пусто — UA по умолчанию; для сайтов с cf_clearance должен совпадать с версией Firefox, в котором получена кука (обычно подставляется сам из compatibility.ini профиля)",
        [
            "which browser the reader pretends to be. Empty = default UA; for sites using cf_clearance it must match the Firefox version that obtained the cookie (normally filled in from the profile's compatibility.ini)",
            "als welcher Browser sich der Reader ausgibt. Leer = Standard-UA; bei Seiten mit cf_clearance muss er zur Firefox-Version passen, die das Cookie erhalten hat (wird normalerweise aus der compatibility.ini des Profils gesetzt)",
            "qué navegador simula el lector. Vacío = UA por defecto; en sitios con cf_clearance debe coincidir con la versión de Firefox que obtuvo la cookie (normalmente se toma de compatibility.ini del perfil)",
            "le navigateur dont le lecteur se réclame. Vide = UA par défaut ; pour les sites à cf_clearance, il doit correspondre à la version de Firefox qui a obtenu le cookie (généralement repris de compatibility.ini du profil)",
            "阅读器伪装的浏览器标识。留空表示默认 UA；对使用 cf_clearance 的站点，必须与取得该 Cookie 的 Firefox 版本一致（通常会自动从配置目录的 compatibility.ini 读取）",
        ],
    ),
    (
        "папка, с которой начинается выбор места сохранения по Y и :save (каталог создаётся при сохранении, ~ раскрывается в домашний); сам файл кладётся в выбранную в списке папку",
        [
            "the folder the save-destination browser starts in on Y and :save (it is created on save, ~ expands to the home directory); the file itself goes into the folder chosen in the list",
            "der Ordner, in dem die Zielauswahl bei Y und :save startet (wird beim Speichern angelegt, ~ wird zum Home-Verzeichnis); die Datei landet in dem in der Liste gewählten Ordner",
            "la carpeta donde empieza el selector de destino con Y y :save (se crea al guardar, ~ se expande al directorio personal); el archivo va a la carpeta elegida en la lista",
            "le dossier où démarre le choix de la destination avec Y et :save (créé à l'enregistrement, ~ s'étend au dossier personnel) ; le fichier va dans le dossier choisi dans la liste",
            "按 Y 和 :save 时保存位置选择器的起始目录（保存时自动创建，~ 展开为主目录）；文件会保存到列表中所选的文件夹",
        ],
    ),
    // ---- short labels / statuses ----
    (
        "по умолчанию",
        ["default", "Standard", "predeterminado", "par défaut", "默认"],
    ),
    (
        "борд: {n}",
        ["boards: {n}", "Boards: {n}", "tableros: {n}", "boards : {n}", "板块：{n}"],
    ),
    (
        "борды: {e}",
        ["boards: {e}", "Boards: {e}", "tableros: {e}", "boards : {e}", "板块：{e}"],
    ),
    (
        "/{board}/: тредов {n}",
        ["/{board}/: {n} threads", "/{board}/: {n} Threads", "/{board}/: {n} hilos", "/{board}/: {n} fils", "/{board}/：{n} 个主题"],
    ),
    (
        "каталог: {e}",
        ["catalog: {e}", "Katalog: {e}", "catálogo: {e}", "catalogue : {e}", "目录：{e}"],
    ),
    (
        "тред {no}: постов {n}",
        ["thread {no}: {n} posts", "Thread {no}: {n} Beiträge", "hilo {no}: {n} publicaciones", "fil {no} : {n} messages", "主题 {no}：{n} 条回复"],
    ),
    (
        "тред: {e}",
        ["thread: {e}", "Thread: {e}", "hilo: {e}", "fil : {e}", "主题：{e}"],
    ),
    (
        "картинка: {e}",
        ["image: {e}", "Bild: {e}", "imagen: {e}", "image : {e}", "图片：{e}"],
    ),
    (
        "не удалось декодировать картинку: {url}",
        ["cannot decode image: {url}", "Bild kann nicht dekodiert werden: {url}", "no se pudo decodificar la imagen: {url}", "impossible de décoder l'image : {url}", "无法解码图片：{url}"],
    ),
    (
        "proxy_all: {v}",
        ["proxy_all: {v}", "proxy_all: {v}", "proxy_all: {v}", "proxy_all : {v}", "proxy_all：{v}"],
    ),
    (
        "неизвестная команда: {line}",
        ["unknown command: {line}", "unbekannter Befehl: {line}", "comando desconocido: {line}", "commande inconnue : {line}", "未知命令：{line}"],
    ),
    (
        "сохранено",
        ["saved", "gespeichert", "guardado", "enregistré", "已保存"],
    ),
    (
        "файл",
        ["file", "Datei", "archivo", "fichier", "文件"],
    ),
    (
        "[нажмите space, чтобы проиграть через {cmd}]",
        [
            "[press space to play via {cmd}]",
            "[Leertaste drücken, um mit {cmd} abzuspielen]",
            "[pulsa space para reproducir con {cmd}]",
            "[appuyez sur espace pour lire avec {cmd}]",
            "[按空格键用 {cmd} 播放]",
        ],
    ),
    (
        "Space — проиграть · Y — сохранить · Esc",
        [
            "Space — play · Y — save · Esc",
            "Leertaste — abspielen · Y — speichern · Esc",
            "Space — reproducir · Y — guardar · Esc",
            "Espace — lire · Y — enregistrer · Échap",
            "Space — 播放 · Y — 保存 · Esc",
        ],
    ),
    (
        "{meta} · Space — проиграть · Y — сохранить · Esc",
        [
            "{meta} · Space — play · Y — save · Esc",
            "{meta} · Leertaste — abspielen · Y — speichern · Esc",
            "{meta} · Space — reproducir · Y — guardar · Esc",
            "{meta} · Espace — lire · Y — enregistrer · Échap",
            "{meta} · Space — 播放 · Y — 保存 · Esc",
        ],
    ),
    (
        "Space / Enter (видео)",
        [
            "Space / Enter (video)",
            "Leertaste / Enter (Video)",
            "Space / Enter (vídeo)",
            "Espace / Entrée (vidéo)",
            "Space / Enter（视频）",
        ],
    ),
    (
        "проиграть видео командой плеера (player_cmd, по умолчанию mpv): файл скачивается в кэш (если ещё не скачан), затем открывается в плеере",
        [
            "play the video with the player command (player_cmd, mpv by default): the file is downloaded into the cache (if not cached yet) and then opened in the player",
            "Video mit dem Player-Befehl abspielen (player_cmd, standardmäßig mpv): die Datei wird in den Cache geladen (falls noch nicht vorhanden) und dann im Player geöffnet",
            "reproducir el vídeo con el comando del reproductor (player_cmd, mpv por defecto): el archivo se descarga en la caché (si aún no está) y luego se abre en el reproductor",
            "lire la vidéo avec la commande du lecteur (player_cmd, mpv par défaut) : le fichier est téléchargé dans le cache (s'il n'y est pas encore), puis ouvert dans le lecteur",
            "用播放器命令播放视频（player_cmd，默认为 mpv）：文件会下载到缓存（如果尚未缓存），然后在播放器中打开",
        ],
    ),
    (
        "файл ещё не загружен",
        ["file not loaded yet", "Datei noch nicht geladen", "archivo aún no cargado", "fichier pas encore chargé", "文件尚未加载"],
    ),
    (
        "видео: {e}",
        ["video: {e}", "Video: {e}", "vídeo: {e}", "vidéo : {e}", "视频：{e}"],
    ),
    (
        "видео открыто в {player}: {name}",
        ["video opened in {player}: {name}", "Video in {player} geöffnet: {name}", "vídeo abierto en {player}: {name}", "vidéo ouverte dans {player} : {name}", "视频已在 {player} 中打开：{name}"],
    ),
    (
        "не удалось запустить плеер {player}: {e}",
        ["failed to start player {player}: {e}", "Player {player} konnte nicht gestartet werden: {e}", "no se pudo iniciar el reproductor {player}: {e}", "impossible de lancer le lecteur {player} : {e}", "无法启动播放器 {player}：{e}"],
    ),
    (
        "загружаю видео… {pct}% ({mb} МБ)",
        ["loading video… {pct}% ({mb} MB)", "Video wird geladen… {pct}% ({mb} MB)", "cargando vídeo… {pct}% ({mb} MB)", "chargement de la vidéo… {pct}% ({mb} Mo)", "正在加载视频… {pct}%（{mb} MB）"],
    ),
    (
        "загружаю видео… {mb} МБ",
        ["loading video… {mb} MB", "Video wird geladen… {mb} MB", "cargando vídeo… {mb} MB", "chargement de la vidéo… {mb} Mo", "正在加载视频… {mb} MB"],
    ),
    (
        "видео воспроизводится в {player}",
        ["video is playing in {player}", "Video läuft in {player}", "el vídeo se reproduce en {player}", "la vidéo est lue dans {player}", "视频正在 {player} 中播放"],
    ),
    (
        "видео готово — Enter открывает {player}",
        ["video ready — Enter opens {player}", "Video bereit — Enter öffnet {player}", "vídeo listo — Enter abre {player}", "vidéo prête — Entrée ouvre {player}", "视频已就绪 — Enter 打开 {player}"],
    ),
    (
        "ошибка видео: {e}",
        ["video error: {e}", "Video-Fehler: {e}", "error de vídeo: {e}", "erreur vidéo : {e}", "视频错误：{e}"],
    ),
    (
        "видео: нажмите Enter, чтобы загрузить",
        ["video: press Enter to download", "Video: Enter drücken zum Laden", "vídeo: pulse Enter para descargar", "vidéo : appuyez sur Entrée pour télécharger", "视频：按 Enter 下载"],
    ),
    (
        "видео ещё загружается…",
        ["video is still downloading…", "Video wird noch geladen…", "el vídeo aún se está descargando…", "la vidéo est encore en cours de téléchargement…", "视频仍在下载中…"],
    ),
    (
        "скачиваю видео для сохранения…",
        ["downloading video to save…", "Video wird zum Speichern geladen…", "descargando vídeo para guardar…", "téléchargement de la vidéo pour l'enregistrer…", "正在下载视频以便保存…"],
    ),
    (
        "видео нельзя скопировать в буфер обмена — сохраните на диск (Y)",
        [
            "a video cannot be copied to the clipboard — save it to disk (Y)",
            "Ein Video kann nicht in die Zwischenablage kopiert werden — speichere es auf der Festplatte (Y)",
            "un vídeo no se puede copiar al portapapeles — guárdelo en disco (Y)",
            "une vidéo ne peut pas être copiée dans le presse-papiers — enregistrez-la sur le disque (Y)",
            "视频无法复制到剪贴板 — 请保存到磁盘（Y）",
        ],
    ),
    (
        "Вложения и ответы поста  (j/k — выбор, Enter — открыть, Esc — назад)",
        [
            "Post files and replies  (j/k — select, Enter — open, Esc — back)",
            "Dateien und Antworten des Beitrags  (j/k — wählen, Enter — öffnen, Esc — zurück)",
            "Archivos y respuestas de la publicación  (j/k — elegir, Enter — abrir, Esc — atrás)",
            "Fichiers et réponses du message  (j/k — choisir, Entrée — ouvrir, Échap — retour)",
            "帖子文件与回复（j/k — 选择，Enter — 打开，Esc — 返回）",
        ],
    ),
    (
        "прокси",
        ["proxy", "Proxy", "proxy", "proxy", "代理"],
    ),
    (
        "куки Firefox",
        [
            "Firefox cookies",
            "Firefox-Cookies",
            "cookies de Firefox",
            "cookies Firefox",
            "Firefox Cookie",
        ],
    ),
    (
        "загружаю борды {site}",
        [
            "loading boards of {site}",
            "lade Boards von {site}",
            "cargando tableros de {site}",
            "chargement des boards de {site}",
            "正在加载 {site} 的板块",
        ],
    ),
    (
        "загружаю каталог /{board}/",
        [
            "loading catalog /{board}/",
            "lade Katalog /{board}/",
            "cargando catálogo /{board}/",
            "chargement du catalogue /{board}/",
            "正在加载目录 /{board}/",
        ],
    ),
    (
        "загружаю тред {no}",
        [
            "loading thread {no}",
            "lade Thread {no}",
            "cargando hilo {no}",
            "chargement du fil {no}",
            "正在加载串 {no}",
        ],
    ),
    (
        "загружаю список борд сайта {site}…",
        [
            "loading the board list of {site}…",
            "lade die Board-Liste von {site}…",
            "cargando la lista de tableros de {site}…",
            "chargement de la liste des boards de {site}…",
            "正在加载 {site} 的板块列表…",
        ],
    ),
    (
        "не удалось загрузить список борд: {e}",
        [
            "failed to load the board list: {e}",
            "Board-Liste konnte nicht geladen werden: {e}",
            "no se pudo cargar la lista de tableros: {e}",
            "impossible de charger la liste des boards : {e}",
            "加载板块列表失败：{e}",
        ],
    ),
    (
        "Проверьте прокси и профиль Firefox (s — настройки), затем r — повторить загрузку.\nb — список борд сайта, :set site <site> — сменить сайт, ? — хоткеи и команды.",
        [
            "Check the proxy and the Firefox profile (s — settings), then r retries the load.\nb — board list of the site, :set site <site> — switch site, ? — keys and commands.",
            "Prüfe Proxy und Firefox-Profil (s — Einstellungen), dann lädt r erneut.\nb — Board-Liste der Seite, :set site <site> — Seite wechseln, ? — Tasten und Befehle.",
            "Comprueba el proxy y el perfil de Firefox (s — ajustes), luego r reintenta la carga.\nb — lista de tableros del sitio, :set site <site> — cambiar de sitio, ? — teclas y comandos.",
            "Vérifiez le proxy et le profil Firefox (s — réglages), puis r relance le chargement.\nb — liste des boards du site, :set site <site> — changer de site, ? — touches et commandes.",
            "请检查代理和 Firefox 配置（s — 设置），然后按 r 重试加载。\nb — 该站点的板块列表，:set site <site> — 切换站点，? — 快捷键与命令。",
        ],
    ),
    (
        "Обычно это занимает пару секунд. :set site <site> — сменить сайт, ? — хоткеи и команды.",
        [
            "This usually takes a couple of seconds. :set site <site> — switch site, ? — keys and commands.",
            "Das dauert meist ein paar Sekunden. :set site <site> — Seite wechseln, ? — Tasten und Befehle.",
            "Suele tardar un par de segundos. :set site <site> — cambiar de sitio, ? — teclas y comandos.",
            "Cela prend généralement quelques secondes. :set site <site> — changer de site, ? — touches et commandes.",
            "通常只需几秒钟。:set site <site> — 切换站点，? — 快捷键与命令。",
        ],
    ),
    (
        "выберите сайт",
        [
            "choose a site",
            "Seite wählen",
            "elige un sitio",
            "choisissez un site",
            "请选择站点",
        ],
    ),
    (
        "chud · сайты ({n})",
        [
            "chud · sites ({n})",
            "chud · Seiten ({n})",
            "chud · sitios ({n})",
            "chud · sites ({n})",
            "chud · 站点（{n}）",
        ],
    ),
    (
        "? — справка",
        ["? — help", "? — Hilfe", "? — ayuda", "? — aide", "? — 帮助"],
    ),
    (
        "[закреп] ",
        ["[pinned] ", "[fixiert] ", "[fijado] ", "[épinglé] ", "[置顶] "],
    ),
    (
        "тема: {name}",
        [
            "theme: {name}",
            "Theme: {name}",
            "tema: {name}",
            "thème : {name}",
            "主题：{name}",
        ],
    ),
    (
        "тема: без изменений",
        [
            "theme: unchanged",
            "Theme: unverändert",
            "tema: sin cambios",
            "thème : inchangé",
            "主题：未更改",
        ],
    ),
    (
        "шрифт: {name}",
        [
            "font: {name}",
            "Schrift: {name}",
            "fuente: {name}",
            "police : {name}",
            "字体：{name}",
        ],
    ),
    (
        "шрифт: без изменений",
        [
            "font: unchanged",
            "Schrift: unverändert",
            "fuente: sin cambios",
            "police : inchangée",
            "字体：未更改",
        ],
    ),
    (
        "язык: {name}",
        [
            "language: {name}",
            "Sprache: {name}",
            "idioma: {name}",
            "langue : {name}",
            "语言：{name}",
        ],
    ),
    (
        "язык: без изменений",
        [
            "language: unchanged",
            "Sprache: unverändert",
            "idioma: sin cambios",
            "langue : inchangée",
            "语言：未更改",
        ],
    ),
    (
        "шрифт не найден: {v}",
        [
            "font not found: {v}",
            "Schrift nicht gefunden: {v}",
            "fuente no encontrada: {v}",
            "police introuvable : {v}",
            "未找到字体：{v}",
        ],
    ),
    (
        "шрифт не загрузился: {e}",
        [
            "font failed to load: {e}",
            "Schrift konnte nicht geladen werden: {e}",
            "no se pudo cargar la fuente: {e}",
            "échec du chargement de la police : {e}",
            "字体加载失败：{e}",
        ],
    ),
    (
        "proxy_all: on или off",
        [
            "proxy_all: on or off",
            "proxy_all: on oder off",
            "proxy_all: on u off",
            "proxy_all : on ou off",
            "proxy_all：on 或 off",
        ],
    ),
    (
        ":set {key} — неизвестный параметр (есть: {list})",
        [
            ":set {key} — unknown parameter (known: {list})",
            ":set {key} — unbekannter Parameter (bekannt: {list})",
            ":set {key} — parámetro desconocido (disponibles: {list})",
            ":set {key} — paramètre inconnu (disponibles : {list})",
            ":set {key} — 未知参数（可用：{list}）",
        ],
    ),
    (
        "config.json не разобран ({err}); взяты дефолты, старый файл сохранён как {bak}",
        [
            "config.json could not be parsed ({err}); using defaults, the old file was saved as {bak}",
            "config.json konnte nicht gelesen werden ({err}); Standardwerte werden benutzt, die alte Datei liegt als {bak}",
            "no se pudo interpretar config.json ({err}); se usan los valores por defecto, el archivo antiguo se guardó como {bak}",
            "config.json illisible ({err}) ; valeurs par défaut utilisées, l'ancien fichier est conservé sous {bak}",
            "无法解析 config.json（{err}）；已使用默认配置，旧文件另存为 {bak}",
        ],
    ),
    // ---- image viewer / copy / save ----
    (
        "загружаю картинку…",
        [
            "loading image…",
            "lade Bild…",
            "cargando imagen…",
            "chargement de l'image…",
            "正在加载图片…",
        ],
    ),
    (
        "картинка ещё не загружена",
        [
            "image is not loaded yet",
            "Bild ist noch nicht geladen",
            "la imagen aún no está cargada",
            "l'image n'est pas encore chargée",
            "图片尚未加载",
        ],
    ),
    (
        "не удалось открыть картинку: {e}",
        [
            "failed to open image: {e}",
            "Bild konnte nicht geöffnet werden: {e}",
            "no se pudo abrir la imagen: {e}",
            "impossible d'ouvrir l'image : {e}",
            "打开图片失败：{e}",
        ],
    ),
    (
        "не удалось перекодировать в PNG: {e}",
        [
            "failed to convert to PNG: {e}",
            "Konvertierung nach PNG fehlgeschlagen: {e}",
            "no se pudo convertir a PNG: {e}",
            "échec de la conversion en PNG : {e}",
            "转换为 PNG 失败：{e}",
        ],
    ),
    (
        "буфер обмена: {e}",
        [
            "clipboard: {e}",
            "Zwischenablage: {e}",
            "portapapeles: {e}",
            "presse-papiers : {e}",
            "剪贴板：{e}",
        ],
    ),
    (
        "картинка скопирована в буфер обмена (image/png)",
        [
            "image copied to the clipboard (image/png)",
            "Bild in die Zwischenablage kopiert (image/png)",
            "imagen copiada al portapapeles (image/png)",
            "image copiée dans le presse-papiers (image/png)",
            "图片已复制到剪贴板（image/png）",
        ],
    ),
    (
        "xclip завершился с кодом {code}",
        [
            "xclip exited with code {code}",
            "xclip endete mit Code {code}",
            "xclip terminó con código {code}",
            "xclip s'est terminé avec le code {code}",
            "xclip 退出码为 {code}",
        ],
    ),
    (
        "не удалось запустить xclip: {e}",
        [
            "failed to run xclip: {e}",
            "xclip konnte nicht gestartet werden: {e}",
            "no se pudo ejecutar xclip: {e}",
            "impossible de lancer xclip : {e}",
            "无法启动 xclip：{e}",
        ],
    ),
    (
        "не удалось создать {dir}: {e}",
        [
            "failed to create {dir}: {e}",
            "{dir} konnte nicht angelegt werden: {e}",
            "no se pudo crear {dir}: {e}",
            "impossible de créer {dir} : {e}",
            "无法创建 {dir}：{e}",
        ],
    ),
    (
        "сохранено: {path}",
        [
            "saved: {path}",
            "gespeichert: {path}",
            "guardado: {path}",
            "enregistré : {path}",
            "已保存：{path}",
        ],
    ),
    (
        "не удалось сохранить: {e}",
        [
            "failed to save: {e}",
            "Speichern fehlgeschlagen: {e}",
            "no se pudo guardar: {e}",
            "échec de l'enregistrement : {e}",
            "保存失败：{e}",
        ],
    ),
    (
        "нечего копировать: откройте картинку (Enter/i в треде)",
        [
            "nothing to copy: open an image (Enter/i in a thread)",
            "nichts zu kopieren: öffne ein Bild (Enter/i im Thread)",
            "nada que copiar: abre una imagen (Enter/i en un hilo)",
            "rien à copier : ouvrez une image (Entrée/i dans un fil)",
            "没有可复制的内容：请先打开图片（串内按 Enter/i）",
        ],
    ),
    (
        "нечего сохранять: откройте картинку (Enter/i в треде)",
        [
            "nothing to save: open an image (Enter/i in a thread)",
            "nichts zu speichern: öffne ein Bild (Enter/i im Thread)",
            "nada que guardar: abre una imagen (Enter/i en un hilo)",
            "rien à enregistrer : ouvrez une image (Entrée/i dans un fil)",
            "没有可保存的内容：请先打开图片（串内按 Enter/i）",
        ],
    ),
    (
        "картинки открываются в треде: откройте тред и нажмите Enter на посте",
        [
            "images open in a thread: open a thread and press Enter on a post",
            "Bilder öffnen sich im Thread: öffne einen Thread und drücke Enter auf einem Beitrag",
            "las imágenes se abren en un hilo: abre un hilo y pulsa Enter en un mensaje",
            "les images s'ouvrent dans un fil : ouvrez un fil et appuyez sur Entrée sur un message",
            "图片在串内打开：请先打开串，再在帖子上按 Enter",
        ],
    ),
    (
        "в этом посте нет картинок",
        [
            "this post has no images",
            "dieser Beitrag enthält keine Bilder",
            "este mensaje no tiene imágenes",
            "ce message ne contient pas d'image",
            "该帖子没有图片",
        ],
    ),
    (
        "n/p · y — копировать · Y — сохранить · Esc",
        [
            "n/p · y — copy · Y — save · Esc",
            "n/p · y — kopieren · Y — speichern · Esc",
            "n/p · y — copiar · Y — guardar · Esc",
            "n/p · y — copier · Y — enregistrer · Échap",
            "n/p · y — 复制 · Y — 保存 · Esc",
        ],
    ),
    (
        "{meta} · n/p · y — копировать · Y — сохранить · Esc",
        [
            "{meta} · n/p · y — copy · Y — save · Esc",
            "{meta} · n/p · y — kopieren · Y — speichern · Esc",
            "{meta} · n/p · y — copiar · Y — guardar · Esc",
            "{meta} · n/p · y — copier · Y — enregistrer · Échap",
            "{meta} · n/p · y — 复制 · Y — 保存 · Esc",
        ],
    ),
    (
        "n/p · y копир. · Y сохр. · Esc",
        [
            "n/p · y copy · Y save · Esc",
            "n/p · y kopier. · Y speich. · Esc",
            "n/p · y copiar · Y guardar · Esc",
            "n/p · y copier · Y enreg. · Échap",
            "n/p · y 复制 · Y 保存 · Esc",
        ],
    ),
    (
        "y копир. · Y сохр. · Esc",
        [
            "y copy · Y save · Esc",
            "y kopier. · Y speich. · Esc",
            "y copiar · Y guardar · Esc",
            "y copier · Y enreg. · Échap",
            "y 复制 · Y 保存 · Esc",
        ],
    ),
    (
        "Y — сохранить · Esc",
        [
            "Y — save · Esc",
            "Y — speichern · Esc",
            "Y — guardar · Esc",
            "Y — enregistrer · Échap",
            "Y — 保存 · Esc",
        ],
    ),
    (
        "Esc — закрыть",
        [
            "Esc — close",
            "Esc — schließen",
            "Esc — cerrar",
            "Échap — fermer",
            "Esc — 关闭",
        ],
    ),
    // ---- help modal ----
    (
        "Справка: хоткеи и команды",
        [
            "Help: keys and commands",
            "Hilfe: Tasten und Befehle",
            "Ayuda: teclas y comandos",
            "Aide : touches et commandes",
            "帮助：快捷键与命令",
        ],
    ),
    (
        "Горячие клавиши",
        [
            "Key bindings",
            "Tastenbelegung",
            "Atajos de teclado",
            "Raccourcis clavier",
            "快捷键",
        ],
    ),
    (
        "Просмотр картинок (в треде)",
        [
            "Image viewer (in a thread)",
            "Bildbetrachter (im Thread)",
            "Visor de imágenes (en un hilo)",
            "Visionneuse d'images (dans un fil)",
            "图片查看（串内）",
        ],
    ),
    (
        "Команды (вводятся после  :)",
        [
            "Commands (typed after  :)",
            "Befehle (nach  :  eingeben)",
            "Comandos (se escriben tras  :)",
            "Commandes (à taper après  :)",
            "命令（在  :  后输入）",
        ],
    ),
    (
        "j/k, PgDn/PgUp — прокрутка {pct}% · Esc — закрыть",
        [
            "j/k, PgDn/PgUp — scroll {pct}% · Esc — close",
            "j/k, PgDn/PgUp — scrollen {pct}% · Esc — schließen",
            "j/k, PgDn/PgUp — desplazar {pct}% · Esc — cerrar",
            "j/k, PgDn/PgUp — défilement {pct}% · Échap — fermer",
            "j/k、PgDn/PgUp — 滚动 {pct}% · Esc — 关闭",
        ],
    ),
    (
        "вниз / вверх по элементам (сайты, борды, треды, посты)",
        [
            "down / up through items (sites, boards, threads, posts)",
            "abwärts / aufwärts durch die Einträge (Seiten, Boards, Threads, Beiträge)",
            "abajo / arriba por los elementos (sitios, tableros, hilos, mensajes)",
            "descendre / monter dans les éléments (sites, boards, fils, messages)",
            "向下 / 向上移动（站点、板块、串、帖子）",
        ],
    ),
    (
        "в начало / в конец списка или треда",
        [
            "to the top / bottom of the list or thread",
            "an den Anfang / ans Ende der Liste oder des Threads",
            "al principio / final de la lista o del hilo",
            "au début / à la fin de la liste ou du fil",
            "到列表或串的开头 / 结尾",
        ],
    ),
    (
        "на полстраницы вниз / вверх (в треде и списках)",
        [
            "half a page down / up (threads and lists)",
            "eine halbe Seite abwärts / aufwärts (Thread und Listen)",
            "media página abajo / arriba (hilos y listas)",
            "une demi-page vers le bas / le haut (fils et listes)",
            "向下 / 向上翻半页（串和列表）",
        ],
    ),
    (
        "сайт → борды; борда → каталог; тред → открыть тред; в треде и модалке поста — вложения и ответы поста: файлы и ссылки >>no (при нескольких — список, при выборе — превью; ссылка открывает пост)",
        [
            "site → boards; board → catalog; thread → open thread; in a thread and the post modal — the post's files and >>no replies (several entries open a list; a selection shows the preview; a >>no opens the post)",
            "Seite → Boards; Board → Katalog; Thread → Thread öffnen; im Thread und Beitragsfenster — Dateien und >>no-Antworten des Beitrags (mehrere Einträge öffnen eine Liste, eine Auswahl zeigt die Vorschau; ein >>no öffnet den Beitrag)",
            "sitio → tableros; tablero → catálogo; hilo → abrir hilo; en un hilo y en la ventana del post — archivos y respuestas >>no de la publicación (varias entradas abren una lista, al elegir se muestra la vista previa; un >>no abre la publicación)",
            "site → boards ; board → catalogue ; fil → ouvrir le fil ; dans un fil et la fenêtre du message — fichiers et réponses >>no du message (plusieurs entrées ouvrent une liste, une sélection affiche l'aperçu ; un >>no ouvre le message)",
            "站点 → 板块；板块 → 目录；串 → 打开串；串内和帖子窗口中 — 帖子的文件与 >>no 回复（多项时显示列表，选中后显示预览；>>no 打开该帖）",
        ],
    ),
    (
        "открыть вложения и ответы выбранного поста (в треде)",
        [
            "open the selected post's files and >>no replies (in a thread)",
            "Dateien und >>no-Antworten des gewählten Beitrags öffnen (im Thread)",
            "abrir los archivos y respuestas >>no del mensaje seleccionado (en un hilo)",
            "ouvrir les fichiers et réponses >>no du message sélectionné (dans un fil)",
            "打开所选帖子的文件与 >>no 回复（串内）",
        ],
    ),
    (
        "назад: тред → список тредов → список борд → список сайтов",
        [
            "back: thread → thread list → board list → site list",
            "zurück: Thread → Thread-Liste → Board-Liste → Seitenliste",
            "atrás: hilo → lista de hilos → lista de tableros → lista de sitios",
            "retour : fil → liste des fils → liste des boards → liste des sites",
            "返回：串 → 串列表 → 板块列表 → 站点列表",
        ],
    ),
    (
        "переключить фокус: список ↔ тред (широкое окно)",
        [
            "toggle focus: list ↔ thread (wide window)",
            "Fokus wechseln: Liste ↔ Thread (breites Fenster)",
            "cambiar foco: lista ↔ hilo (ventana ancha)",
            "changer le focus : liste ↔ fil (fenêtre large)",
            "切换焦点：列表 ↔ 串（宽窗口）",
        ],
    ),
    (
        "к списку сайтов (первый экран)",
        [
            "to the site list (first screen)",
            "zur Seitenliste (erster Bildschirm)",
            "a la lista de sitios (primera pantalla)",
            "vers la liste des sites (premier écran)",
            "回到站点列表（首屏）",
        ],
    ),
    (
        "обновить (борды / каталог / тред)",
        [
            "reload (boards / catalog / thread)",
            "neu laden (Boards / Katalog / Thread)",
            "recargar (tableros / catálogo / hilo)",
            "recharger (boards / catalogue / fil)",
            "重新加载（板块 / 目录 / 串）",
        ],
    ),
    (
        "следующая / предыдущая тема",
        [
            "next / previous theme",
            "nächstes / vorheriges Theme",
            "tema siguiente / anterior",
            "thème suivant / précédent",
            "下一个 / 上一个主题",
        ],
    ),
    (
        "настройки: site, theme, font и lang (списки с предпросмотром), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd",
        [
            "settings: site, theme, font and lang (preview lists), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd",
            "Einstellungen: site, theme, font und lang (Listen mit Vorschau), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd",
            "ajustes: site, theme, font y lang (listas con vista previa), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd",
            "réglages : site, theme, font et lang (listes avec aperçu), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd",
            "设置：site、theme、font、lang（带预览的列表），proxy、proxy_all、proxy_sites、firefox_profile、user_agent、save_dir、player_cmd",
        ],
    ),
    (
        "эта справка (закрыть — Esc, q или ?; прокрутка — j/k, PgDn/PgUp)",
        [
            "this help (close with Esc, q or ?; scroll with j/k, PgDn/PgUp)",
            "diese Hilfe (schließen mit Esc, q oder ?; scrollen mit j/k, PgDn/PgUp)",
            "esta ayuda (cerrar con Esc, q o ?; desplazar con j/k, PgDn/PgUp)",
            "cette aide (fermer avec Échap, q ou ? ; défiler avec j/k, PgDn/PgUp)",
            "本帮助（Esc、q 或 ? 关闭；j/k、PgDn/PgUp 滚动）",
        ],
    ),
    (
        "выход",
        ["quit", "beenden", "salir", "quitter", "退出"],
    ),
    (
        "эта справка",
        ["this help", "diese Hilfe", "esta ayuda", "cette aide", "本帮助"],
    ),
    (
        "скопировать открытую картинку в буфер обмена (то же, что y)",
        [
            "copy the open image to the clipboard (same as y)",
            "das offene Bild in die Zwischenablage kopieren (wie y)",
            "copiar la imagen abierta al portapapeles (igual que y)",
            "copier l'image ouverte dans le presse-papiers (comme y)",
            "将当前图片复制到剪贴板（同 y）",
        ],
    ),
    (
        "выбрать папку и сохранить открытую картинку или видео (то же, что Y)",
        [
            "pick a folder and save the open image or video there (same as Y)",
            "einen Ordner wählen und das offene Bild oder Video dort speichern (wie Y)",
            "elegir una carpeta y guardar allí la imagen o el vídeo abiertos (igual que Y)",
            "choisir un dossier et y enregistrer l'image ou la vidéo ouverte (comme Y)",
            "选择文件夹并将当前图片或视频保存到那里（同 Y）",
        ],
    ),
    (
        "сменить тему, напр. :theme nord (список — в src/theme.rs)",
        [
            "switch the theme, e.g. :theme nord (list in src/theme.rs)",
            "Theme wechseln, z. B. :theme nord (Liste in src/theme.rs)",
            "cambiar el tema, p. ej. :theme nord (lista en src/theme.rs)",
            "changer de thème, p. ex. :theme nord (liste dans src/theme.rs)",
            "切换主题，例如 :theme nord（列表见 src/theme.rs）",
        ],
    ),
    (
        "сайт: dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
        [
            "site: dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
            "Seite: dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
            "sitio: dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
            "site : dvach, 4chan, lainchan, leftypol, endchan, kohlchan",
            "站点：dvach、4chan、lainchan、leftypol、endchan、kohlchan",
        ],
    ),
    (
        "SOCKS-прокси, напр. socks5h://127.0.0.1:9050; пусто — без прокси",
        [
            "SOCKS proxy, e.g. socks5h://127.0.0.1:9050; empty = no proxy",
            "SOCKS-Proxy, z. B. socks5h://127.0.0.1:9050; leer = kein Proxy",
            "proxy SOCKS, p. ej. socks5h://127.0.0.1:9050; vacío = sin proxy",
            "proxy SOCKS, p. ex. socks5h://127.0.0.1:9050 ; vide = sans proxy",
            "SOCKS 代理，例如 socks5h://127.0.0.1:9050；留空表示不使用代理",
        ],
    ),
    (
        "папка профиля Firefox с cookies.sqlite",
        [
            "Firefox profile directory containing cookies.sqlite",
            "Firefox-Profilordner mit cookies.sqlite",
            "carpeta del perfil de Firefox con cookies.sqlite",
            "dossier du profil Firefox contenant cookies.sqlite",
            "包含 cookies.sqlite 的 Firefox 配置目录",
        ],
    ),
    (
        "User-Agent",
        ["User-Agent", "User-Agent", "User-Agent", "User-Agent", "User-Agent"],
    ),
    (
        "стартовая папка для выбора места сохранения по Y / :save (по умолчанию ~/Pictures/chud)",
        [
            "the starting folder of the save-destination browser on Y / :save (default ~/Pictures/chud)",
            "der Startordner der Zielauswahl bei Y / :save (Standard ~/Pictures/chud)",
            "la carpeta inicial del selector de destino con Y / :save (por defecto ~/Pictures/chud)",
            "le dossier de départ du choix de destination avec Y / :save (par défaut ~/Pictures/chud)",
            "Y / :save 保存位置选择器的起始目录（默认 ~/Pictures/chud）",
        ],
    ),
    (
        "on — все сайты через прокси, off — только proxy_sites и need_proxy",
        [
            "on — every site through the proxy, off — only proxy_sites and need_proxy",
            "on — alle Seiten über den Proxy, off — nur proxy_sites und need_proxy",
            "on — todos los sitios por el proxy, off — solo proxy_sites y need_proxy",
            "on — tous les sites via le proxy, off — seulement proxy_sites et need_proxy",
            "on — 所有站点走代理，off — 仅 proxy_sites 和 need_proxy",
        ],
    ),
    (
        "какие сайты дополнительно пускать через прокси (пусто/none — очистить)",
        [
            "extra sites to route through the proxy (empty/none clears)",
            "welche Seiten zusätzlich über den Proxy gehen (leer/none leert)",
            "qué sitios usarán el proxy además (vacío/none borra)",
            "quels sites passer en plus par le proxy (vide/none vide)",
            "额外走代理的站点（留空或 none 清空）",
        ],
    ),
    (
        ":set font <имя>",
        [
            ":set font <name>",
            ":set font <Name>",
            ":set font <nombre>",
            ":set font <nom>",
            ":set font <名称>",
        ],
    ),
    (
        ":set lang <код>",
        [
            ":set lang <code>",
            ":set lang <Code>",
            ":set lang <código>",
            ":set lang <code>",
            ":set lang <代码>",
        ],
    ),
    (
        "шрифт по имени семейства или пути к файлу (пусто — по умолчанию)",
        [
            "font by family name or file path (empty = default)",
            "Schrift per Familienname oder Dateipfad (leer = Standard)",
            "fuente por nombre de familia o ruta de archivo (vacío = predeterminada)",
            "police par nom de famille ou chemin de fichier (vide = par défaut)",
            "按字体族名或文件路径指定字体（留空表示默认）",
        ],
    ),
    (
        "язык интерфейса: ru, en, de, es, fr, zh",
        [
            "interface language: ru, en, de, es, fr, zh",
            "Sprache der Oberfläche: ru, en, de, es, fr, zh",
            "idioma de la interfaz: ru, en, de, es, fr, zh",
            "langue de l'interface : ru, en, de, es, fr, zh",
            "界面语言：ru、en、de、es、fr、zh",
        ],
    ),
    (
        "следующая / предыдущая картинка треда",
        [
            "next / previous image in the thread",
            "nächstes / vorheriges Bild des Threads",
            "imagen siguiente / anterior del hilo",
            "image suivante / précédente du fil",
            "串内的下一张 / 上一张图片",
        ],
    ),
    (
        "скопировать картинку в буфер обмена (image/png)",
        [
            "copy the image to the clipboard (image/png)",
            "Bild in die Zwischenablage kopieren (image/png)",
            "copiar la imagen al portapapeles (image/png)",
            "copier l'image dans le presse-papiers (image/png)",
            "复制图片到剪贴板（image/png）",
        ],
    ),
    (
        "сохранить картинку или видео: открывается список папок, начиная с save_dir (Space — войти в папку, Enter — сохранить в выбранную, Esc — отмена); для видео файл берётся из кэша, без повторной загрузки",
        [
            "save the image or video: a folder list opens starting at save_dir (Space — open the folder, Enter — save into it, Esc — cancel); a video is copied from the cache without downloading it again",
            "Bild oder Video speichern: eine Ordnerliste ab save_dir öffnet sich (Space — Ordner öffnen, Enter — hinein speichern, Esc — abbrechen); ein Video kommt ohne erneuten Download aus dem Cache",
            "guardar la imagen o el vídeo: se abre una lista de carpetas desde save_dir (Space — abrir la carpeta, Enter — guardar en ella, Esc — cancelar); el vídeo se copia de la caché sin volver a descargarlo",
            "enregistrer l'image ou la vidéo : une liste de dossiers s'ouvre à partir de save_dir (Espace — ouvrir le dossier, Entrée — y enregistrer, Échap — annuler) ; la vidéo est copiée du cache sans être retéléchargée",
            "保存图片或视频：从 save_dir 打开文件夹列表（Space — 打开文件夹，Enter — 保存到该文件夹，Esc — 取消）；视频从缓存复制，不会重新下载",
        ],
    ),
    (
        "Esc / q",
        ["Esc / q", "Esc / q", "Esc / q", "Échap / q", "Esc / q"],
    ),
    (
        "закрыть просмотр; запущенный плеер при этом останавливается",
        [
            "close the viewer; the launched player is stopped",
            "Ansicht schließen; der gestartete Player wird dabei beendet",
            "cerrar el visor; el reproductor iniciado se detiene",
            "fermer la visionneuse ; le lecteur lancé est arrêté",
            "关闭查看器；已启动的播放器随即停止",
        ],
    ),
    // ---- key / command labels containing words ----
    (
        "j / k  или  ↓ / ↑",
        [
            "j / k  or  ↓ / ↑",
            "j / k  oder  ↓ / ↑",
            "j / k  o  ↓ / ↑",
            "j / k  ou  ↓ / ↑",
            "j / k  或  ↓ / ↑",
        ],
    ),
    (
        "?  или  :help",
        [
            "?  or  :help",
            "?  oder  :help",
            "?  o  :help",
            "?  ou  :help",
            "?  或  :help",
        ],
    ),
    (
        "n / p  или  j / k",
        [
            "n / p  or  j / k",
            "n / p  oder  j / k",
            "n / p  o  j / k",
            "n / p  ou  j / k",
            "n / p  或  j / k",
        ],
    ),
    (
        "y  или  :copy",
        [
            "y  or  :copy",
            "y  oder  :copy",
            "y  o  :copy",
            "y  ou  :copy",
            "y  或  :copy",
        ],
    ),
    (
        "Y  или  :save",
        [
            "Y  or  :save",
            "Y  oder  :save",
            "Y  o  :save",
            "Y  ou  :save",
            "Y  或  :save",
        ],
    ),
    (
        ":theme <имя>",
        [
            ":theme <name>",
            ":theme <Name>",
            ":theme <nombre>",
            ":theme <nom>",
            ":theme <名称>",
        ],
    ),
    (
        ":set ua <строка>",
        [
            ":set ua <string>",
            ":set ua <Zeichenkette>",
            ":set ua <cadena>",
            ":set ua <chaîne>",
            ":set ua <字符串>",
        ],
    ),
    (
        "язык",
        [
            "language",
            "language",
            "language",
            "language",
            "language",
        ],
    ),
    // ---- pickers / settings / modal titles ----
    (
        "Настройки  (j/k — выбор, Enter — правка/переключить, Esc — закрыть и сохранить)",
        [
            "Settings  (j/k — select, Enter — edit/toggle, Esc — close and save)",
            "Einstellungen  (j/k — wählen, Enter — bearbeiten/umschalten, Esc — schließen und speichern)",
            "Ajustes  (j/k — elegir, Enter — editar/alternar, Esc — cerrar y guardar)",
            "Réglages  (j/k — choisir, Entrée — modifier/basculer, Échap — fermer et enregistrer)",
            "设置（j/k — 选择，Enter — 编辑/切换，Esc — 关闭并保存）",
        ],
    ),
    (
        "Выбор языка  (j/k — выбор, Enter — применить, Esc — отмена)",
        [
            "Language  (j/k — select, Enter — apply, Esc — cancel)",
            "Sprache  (j/k — wählen, Enter — übernehmen, Esc — abbrechen)",
            "Idioma  (j/k — elegir, Enter — aplicar, Esc — cancelar)",
            "Langue  (j/k — choisir, Entrée — appliquer, Échap — annuler)",
            "语言（j/k — 选择，Enter — 应用，Esc — 取消）",
        ],
    ),
    (
        "прокрутка {pct}% · колесо мыши / j/k",
        [
            "scroll {pct}% · mouse wheel / j/k",
            "Scrollen {pct}% · Mausrad / j/k",
            "desplazamiento {pct}% · rueda / j/k",
            "défilement {pct}% · molette / j/k",
            "滚动 {pct}% · 滚轮 / j/k",
        ],
    ),
    (
        "Тема ({n}): j/k или мышь — предпросмотр, Enter — применить, Esc — отмена",
        [
            "Theme ({n}): j/k or mouse — preview, Enter — apply, Esc — cancel",
            "Theme ({n}): j/k oder Maus — Vorschau, Enter — übernehmen, Esc — abbrechen",
            "Tema ({n}): j/k o ratón — vista previa, Enter — aplicar, Esc — cancelar",
            "Thème ({n}) : j/k ou souris — aperçu, Entrée — appliquer, Échap — annuler",
            "主题（{n}）：j/k 或鼠标 — 预览，Enter — 应用，Esc — 取消",
        ],
    ),
    (
        "● текущая",
        ["● current", "● aktuell", "● actual", "● actuel", "● 当前"],
    ),
    (
        "{i} из {n} · прокрутка {pct}%",
        [
            "{i} of {n} · scroll {pct}%",
            "{i} von {n} · Scrollen {pct}%",
            "{i} de {n} · desplazamiento {pct}%",
            "{i} sur {n} · défilement {pct}%",
            "{i} / {n} · 滚动 {pct}%",
        ],
    ),
    (
        "Шрифт ({n}): j/k или мышь — предпросмотр, Enter — применить, Esc — отмена",
        [
            "Font ({n}): j/k or mouse — preview, Enter — apply, Esc — cancel",
            "Schrift ({n}): j/k oder Maus — Vorschau, Enter — übernehmen, Esc — abbrechen",
            "Fuente ({n}): j/k o ratón — vista previa, Enter — aplicar, Esc — cancelar",
            "Police ({n}) : j/k ou souris — aperçu, Entrée — appliquer, Échap — annuler",
            "字体（{n}）：j/k 或鼠标 — 预览，Enter — 应用，Esc — 取消",
        ],
    ),
    (
        "Съешь ещё этих мягких булок 0123456789 >>123",
        [
            "The quick brown fox jumps over the lazy dog 0123456789 >>123",
            "Zwölf Boxkämpfer jagen Eva quer über den großen Sylter Deich 0123456789 >>123",
            "El veloz murciélago hindú comía feliz cardillo y kiwi 0123456789 >>123",
            "Portez ce vieux whisky au juge blond qui fume 0123456789 >>123",
            "我能吞下玻璃而不伤身体 0123456789 >>123",
        ],
    ),
    (
        "команда плеера, которую запускает Space/Enter в просмотре видео: по умолчанию mpv, путь к скачанному файлу дописывается в конец. Можно задать свои флаги и плеер (vlc --fullscreen), а также подстановки {file} и {name}",
        [
            "player command started by Space/Enter in the video viewer: default is mpv, the cached file path is appended at the end. You can set your own flags/player (vlc --fullscreen) and use {file} and {name} placeholders",
            "Player-Befehl, den Space/Enter in der Videoansicht startet: Standard ist mpv, der Pfad der geladenen Datei wird hinten angehängt. Eigene Flags/Player möglich (vlc --fullscreen), Platzhalter {file} und {name}",
            "comando del reproductor que lanza Space/Enter en el visor de vídeo: por defecto es mpv, la ruta del archivo descargado se añade al final. Puede usar sus propios flags/reproductor (vlc --fullscreen) y marcadores {file} y {name}",
            "commande du lecteur lancée par Espace/Entrée dans la visionneuse vidéo : par défaut mpv, le chemin du fichier téléchargé est ajouté à la fin. Vous pouvez définir vos options/lecteur (vlc --fullscreen) et utiliser {file} et {name}",
            "视频查看器中按 Space/Enter 启动的播放器命令：默认为 mpv，缓存的路径会附加在末尾。可自定义参数或播放器（vlc --fullscreen），支持 {file} 和 {name} 占位符",
        ],
    ),
    (
        ":set player_cmd <cmd>",
        [
            ":set player_cmd <cmd>",
            ":set player_cmd <Befehl>",
            ":set player_cmd <cmd>",
            ":set player_cmd <cmd>",
            ":set player_cmd <命令>",
        ],
    ),
    (
        "команда плеера для видео (по умолчанию mpv); путь к файлу дописывается в конец, поддерживаются {file} и {name}",
        [
            "player command for videos (mpv by default); the file path is appended at the end, {file} and {name} are supported",
            "Player-Befehl für Videos (standardmäßig mpv); der Dateipfad wird hinten angehängt, {file} und {name} werden unterstützt",
            "comando del reproductor para vídeos (mpv por defecto); la ruta del archivo se añade al final, se admiten {file} y {name}",
            "commande du lecteur pour les vidéos (mpv par défaut) ; le chemin du fichier est ajouté à la fin, {file} et {name} sont pris en charge",
            "视频播放器命令（默认为 mpv）；文件路径附加在末尾，支持 {file} 和 {name}",
        ],
    ),
    // ---- save destination browser ----
    (
        "Куда сохранить: {path}",
        [
            "Save to: {path}",
            "Speichern in: {path}",
            "Guardar en: {path}",
            "Enregistrer dans : {path}",
            "保存到：{path}",
        ],
    ),
    (
        "· эта папка (сохранить сюда)",
        [
            "· this folder (save here)",
            "· dieser Ordner (hier speichern)",
            "· esta carpeta (guardar aquí)",
            "· ce dossier (enregistrer ici)",
            "· 当前文件夹（保存到这里）",
        ],
    ),
    (
        "..  наверх",
        ["..  up", "..  nach oben", "..  subir", "..  dossier parent", "..  上一级"],
    ),
    (
        "Space — открыть папку · Enter — сохранить сюда · Esc — отмена",
        [
            "Space — open folder · Enter — save here · Esc — cancel",
            "Space — Ordner öffnen · Enter — hier speichern · Esc — abbrechen",
            "Space — abrir carpeta · Enter — guardar aquí · Esc — cancelar",
            "Espace — ouvrir le dossier · Entrée — enregistrer ici · Échap — annuler",
            "Space — 打开文件夹 · Enter — 保存到此处 · Esc — 取消",
        ],
    ),
    // ---- link copying and the post modal ----
    (
        "ссылка скопирована: {url}",
        [
            "link copied: {url}",
            "Link kopiert: {url}",
            "enlace copiado: {url}",
            "lien copié : {url}",
            "已复制链接：{url}",
        ],
    ),
    (
        "не удалось скопировать в буфер: {e}",
        [
            "could not copy to the clipboard: {e}",
            "Kopieren in die Zwischenablage fehlgeschlagen: {e}",
            "no se pudo copiar al portapapeles: {e}",
            "impossible de copier dans le presse-papiers : {e}",
            "无法复制到剪贴板：{e}",
        ],
    ),
    (
        "нечего копировать: откройте тред или каталог",
        [
            "nothing to copy: open a thread or the catalog",
            "nichts zu kopieren: öffne einen Thread oder den Katalog",
            "nada que copiar: abre un hilo o el catálogo",
            "rien à copier : ouvrez un fil ou le catalogue",
            "没有可复制的内容：请先打开串或目录",
        ],
    ),
    (
        "пост не найден в этом треде",
        [
            "post not found in this thread",
            "Beitrag in diesem Thread nicht gefunden",
            "publicación no encontrada en este hilo",
            "message introuvable dans ce fil",
            "本串中找不到该帖子",
        ],
    ),
    (
        "в этом посте нет вложений и ссылок",
        [
            "this post has no files and no replies",
            "dieser Beitrag enthält keine Dateien und keine Antworten",
            "esta publicación no tiene archivos ni respuestas",
            "ce message n'a ni fichier ni réponse",
            "该帖子没有文件和回复",
        ],
    ),
    (
        "y — ссылка на пост · Enter — открыть · Esc — назад · PgDn/PgUp — прокрутка",
        [
            "y — post link · Enter — open · Esc — back · PgDn/PgUp — scroll",
            "y — Beitragslink · Enter — öffnen · Esc — zurück · PgDn/PgUp — scrollen",
            "y — enlace de la publicación · Enter — abrir · Esc — atrás · PgDn/PgUp — desplazar",
            "y — lien du message · Entrée — ouvrir · Échap — retour · PgDn/PgUp — défilement",
            "y — 帖子链接 · Enter — 打开 · Esc — 返回 · PgDn/PgUp — 滚动",
        ],
    ),
    (
        "скопировать ссылку: на тред (в каталоге — на выбранный тред) или на пост в открытой модалке поста",
        [
            "copy a link: to the thread (in the catalog — to the selected thread) or to the post shown in the post modal",
            "Link kopieren: zum Thread (im Katalog — zum gewählten Thread) oder zum Beitrag in der Beitragsansicht",
            "copiar un enlace: al hilo (en el catálogo — al hilo seleccionado) o a la publicación mostrada en la ventana de publicación",
            "copier un lien : vers le fil (dans le catalogue — vers le fil sélectionné) ou vers le message affiché dans la fenêtre du message",
            "复制链接：串链接（目录中为所选串）或帖子窗口中所显示的帖子链接",
        ],
    ),
    // ---- external editor composer ----
    (
        "#chud: напишите пост ниже; file:///путь/к/файлу прикрепит файл и будет убран из текста",
        [
            "#chud: write your post below; file:///path/to/file attaches the file and is removed from the text",
            "#chud: schreibe deinen Beitrag unten; file:///Pfad/zu/Datei hängt die Datei an und wird aus dem Text entfernt",
            "#chud: escribe tu publicación abajo; file:///ruta/al/archivo adjunta el archivo y se elimina del texto",
            "#chud: écrivez votre message ci-dessous ; file:///chemin/vers/fichier joint le fichier et est retiré du texte",
            "#chud: 在下方写帖子；file:///文件路径 会附加该文件并从正文中移除",
        ],
    ),
    (
        "#chud: чтобы отправить, оставьте в конце отдельную строку :send",
        [
            "#chud: to send, leave a separate :send line at the end",
            "#chud: zum Senden am Ende eine eigene Zeile :send stehen lassen",
            "#chud: para enviar, deja una línea :send aparte al final",
            "#chud: pour envoyer, laissez une ligne :send séparée à la fin",
            "#chud: 要发送，请在末尾单独留一行 :send",
        ],
    ),
    (
        "#chud: чтобы отменить, оставьте отдельную строку :cancel или удалите этот файл",
        [
            "#chud: to cancel, leave a separate :cancel line or delete this file",
            "#chud: zum Abbrechen eine eigene Zeile :cancel stehen lassen oder diese Datei löschen",
            "#chud: para cancelar, deja una línea :cancel aparte o borra este archivo",
            "#chud: pour annuler, laissez une ligne :cancel séparée ou supprimez ce fichier",
            "#chud: 要取消，请单独留一行 :cancel 或删除此文件",
        ],
    ),
    (
        "сначала откройте доску или тред",
        [
            "open a board or thread first",
            "öffne zuerst ein Board oder einen Thread",
            "abre primero un tablero o un hilo",
            "ouvrez d'abord un forum ou un fil",
            "请先打开版块或主题",
        ],
    ),
    (
        "не удалось создать временный файл поста: {e}",
        [
            "could not create the post temp file: {e}",
            "temporäre Beitragsdatei konnte nicht erstellt werden: {e}",
            "no se pudo crear el archivo temporal de la publicación: {e}",
            "impossible de créer le fichier temporaire du message : {e}",
            "无法创建帖子临时文件：{e}",
        ],
    ),
    (
        "не удалось запустить редактор {editor}: {e}",
        [
            "could not start editor {editor}: {e}",
            "Editor {editor} konnte nicht gestartet werden: {e}",
            "no se pudo iniciar el editor {editor}: {e}",
            "impossible de lancer l'éditeur {editor} : {e}",
            "无法启动编辑器 {editor}：{e}",
        ],
    ),
    (
        "редактор открыт: {path}",
        [
            "editor opened: {path}",
            "Editor geöffnet: {path}",
            "editor abierto: {path}",
            "éditeur ouvert : {path}",
            "编辑器已打开：{path}",
        ],
    ),
    (
        "отправка отменена",
        [
            "sending cancelled",
            "Senden abgebrochen",
            "envío cancelado",
            "envoi annulé",
            "发送已取消",
        ],
    ),
    (
        "пост подготовлен: {chars} символов, файлов: {n}",
        [
            "post prepared: {chars} characters, files: {n}",
            "Beitrag vorbereitet: {chars} Zeichen, Dateien: {n}",
            "publicación preparada: {chars} caracteres, archivos: {n}",
            "message préparé : {chars} caractères, fichiers : {n}",
            "帖子已准备好：{chars} 个字符，文件：{n}",
        ],
    ),
    (
        "не удалось прочитать файл поста: {e}",
        [
            "could not read the post file: {e}",
            "Beitragsdatei konnte nicht gelesen werden: {e}",
            "no se pudo leer el archivo de la publicación: {e}",
            "impossible de lire le fichier du message : {e}",
            "无法读取帖子文件：{e}",
        ],
    ),
    (
        "файл не найден: {path}",
        [
            "file not found: {path}",
            "Datei nicht gefunden: {path}",
            "archivo no encontrado: {path}",
            "fichier introuvable : {path}",
            "找不到文件：{path}",
        ],
    ),
    (
        "Новый пост в /{board}/",
        [
            "New post in /{board}/",
            "Neuer Beitrag in /{board}/",
            "Nueva publicación en /{board}/",
            "Nouveau message dans /{board}/",
            "/{board}/ 新帖子",
        ],
    ),
    (
        "Ответ в /{board}/ · тред {thread}",
        [
            "Reply in /{board}/ · thread {thread}",
            "Antwort in /{board}/ · Thread {thread}",
            "Respuesta en /{board}/ · hilo {thread}",
            "Réponse dans /{board}/ · fil {thread}",
            "/{board}/ 回复 · 主题 {thread}",
        ],
    ),
    (
        "файл: {path}",
        [
            "file: {path}",
            "Datei: {path}",
            "archivo: {path}",
            "fichier : {path}",
            "文件：{path}",
        ],
    ),
    (
        "редактор: {editor}",
        [
            "editor: {editor}",
            "Editor: {editor}",
            "editor: {editor}",
            "éditeur : {editor}",
            "编辑器：{editor}",
        ],
    ),
    (
        "вложения: {n}",
        [
            "attachments: {n}",
            "Anhänge: {n}",
            "adjuntos: {n}",
            "pièces jointes : {n}",
            "附件：{n}",
        ],
    ),
    (
        "… ещё {n}",
        [
            "… and {n} more",
            "… und {n} weitere",
            "… y {n} más",
            "… et {n} de plus",
            "… 另有 {n} 个",
        ],
    ),
    (
        ":send — отправить · :cancel — отменить · Esc — отмена",
        [
            ":send — send · :cancel — cancel · Esc — cancel",
            ":send — senden · :cancel — abbrechen · Esc — abbrechen",
            ":send — enviar · :cancel — cancelar · Esc — cancelar",
            ":send — envoyer · :cancel — annuler · Esc — annuler",
            ":send — 发送 · :cancel — 取消 · Esc — 取消",
        ],
    ),
    (
        "текст пуст",
        [
            "text is empty",
            "Text ist leer",
            "el texto está vacío",
            "le texte est vide",
            "正文为空",
        ],
    ),
    (
        "команда редактора для написания постов (клавиша i): пусто — $VISUAL, затем $EDITOR, иначе vi; путь к временному файлу дописывается в конец, поддерживается подстановка {file}; на dvach в шаблоне есть строка :captcha для ответа капчи, на lainchan её нет; пример: nvim или kitty -e nvim",
        [
            "editor command for posts (i): empty — $VISUAL, then $EDITOR, else vi; the temp file path is appended at the end, {file} substitution is supported; on dvach the template has a :captcha line for the captcha answer, on lainchan it does not; e.g. nvim or kitty -e nvim",
            "Editor-Befehl für Beiträge (i): leer — $VISUAL, dann $EDITOR, sonst vi; der Pfad der temporären Datei wird hinten angehängt, {file}-Substitution wird unterstützt; auf dvach enthält die Vorlage eine Zeile :captcha für die Captcha-Antwort, auf lainchan nicht; z. B. nvim oder kitty -e nvim",
            "comando del editor para publicaciones (i): vacío — $VISUAL, luego $EDITOR, si no vi; la ruta del archivo temporal se añade al final, se admite la sustitución {file}; en dvach la plantilla incluye una línea :captcha para la respuesta del captcha, en lainchan no; p. ej. nvim o kitty -e nvim",
            "commande de l'éditeur pour les messages (i) : vide — $VISUAL, puis $EDITOR, sinon vi ; le chemin du fichier temporaire est ajouté à la fin, la substitution {file} est prise en charge ; sur dvach le modèle contient une ligne :captcha pour la réponse au captcha, sur lainchan non ; ex. nvim ou kitty -e nvim",
            "发帖编辑器命令（i）：留空则依次 $VISUAL、$EDITOR，否则 vi；临时文件路径附加在末尾，支持 {file} 替换；dvach 的模板中有用于填写验证码答案的 :captcha 行，lainchan 没有；例如 nvim 或 kitty -e nvim",
        ],
    ),
    (
        "написать пост во внешнем редакторе (editor_cmd): в треде — ответ, в каталоге/борде — новый тред; file://... в тексте прикрепляет файл, :send отправляет, :cancel или удаление файла отменяет; на dvach в окне показана капча, её номера вписываются в строку :captcha (1-8, -1 — такой фигуры нет среди иконок), на lainchan капчи нет; отправка поддерживается на dvach и lainchan",
        [
            "write a post in an external editor (editor_cmd): in a thread — a reply, in the catalog/board — a new thread; file://... in the text attaches a file, :send posts, :cancel or deleting the file cancels; on dvach the window shows the captcha and its numbers go on the :captcha line (1-8, -1 — that shape is absent from the icons), on lainchan there is no captcha; posting works on dvach and lainchan",
            "Beitrag in einem externen Editor schreiben (editor_cmd): im Thread — eine Antwort, im Katalog/Board — ein neuer Thread; file://... im Text hängt eine Datei an, :send sendet, :cancel oder Löschen der Datei bricht ab; auf dvach zeigt das Fenster das Captcha, seine Nummern stehen in der Zeile :captcha (1-8, -1 — diese Form fehlt unter den Symbolen), auf lainchan gibt es kein Captcha; Senden funktioniert auf dvach und lainchan",
            "escribir una publicación en un editor externo (editor_cmd): en un hilo — una respuesta, en el catálogo/tablero — un hilo nuevo; file://... en el texto adjunta un archivo, :send envía, :cancel o borrar el archivo cancela; en dvach la ventana muestra el captcha y sus números se escriben en la línea :captcha (1-8, -1 — esa figura no está entre los iconos), en lainchan no hay captcha; se puede publicar en dvach y lainchan",
            "écrire un message dans un éditeur externe (editor_cmd) : dans un fil — une réponse, dans le catalogue/forum — un nouveau fil ; file://... dans le texte joint un fichier, :send envoie, :cancel ou supprimer le fichier annule ; sur dvach la fenêtre affiche le captcha et ses numéros s'écrivent sur la ligne :captcha (1-8, -1 — cette forme n'est pas parmi les icônes), sur lainchan il n'y a pas de captcha ; l'envoi fonctionne sur dvach et lainchan",
            "在外部编辑器中写帖子（editor_cmd）：主题中为回复，目录/版块中为新主题；正文中的 file://... 会附加文件，:send 发送，:cancel 或删除文件则取消；dvach 窗口中显示验证码，其编号写在 :captcha 行（1-8，-1 表示图标中没有该图形），lainchan 没有验证码；支持在 dvach 和 lainchan 上发帖",
        ],
    ),
    (
        ":set editor_cmd <cmd>",
        [
            ":set editor_cmd <cmd>",
            ":set editor_cmd <Befehl>",
            ":set editor_cmd <cmd>",
            ":set editor_cmd <cmd>",
            ":set editor_cmd <命令>",
        ],
    ),
    (
        "команда редактора для постов (пусто — $VISUAL, затем $EDITOR, иначе vi); путь к временному файлу дописывается в конец или подставляется вместо {file}",
        [
            "editor command for posts (empty — $VISUAL, then $EDITOR, else vi); the temp file path is appended at the end or substituted for {file}",
            "Editor-Befehl für Beiträge (leer — $VISUAL, dann $EDITOR, sonst vi); der Pfad der temporären Datei wird hinten angehängt oder für {file} eingesetzt",
            "comando del editor para publicaciones (vacío — $VISUAL, luego $EDITOR, si no vi); la ruta del archivo temporal se añade al final o se sustituye por {file}",
            "commande de l'éditeur pour les messages (vide — $VISUAL, puis $EDITOR, sinon vi) ; le chemin du fichier temporaire est ajouté à la fin ou remplace {file}",
            "发帖用的编辑器命令（留空则依次 $VISUAL、$EDITOR，否则 vi）；临时文件路径附加在末尾或替换 {file}",
        ],
    ),
    (
        "настройки: site, theme, font и lang (списки с предпросмотром), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
        [
            "settings: site, theme, font and lang (preview lists), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
            "Einstellungen: site, theme, font und lang (Vorschau-Listen), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
            "ajustes: site, theme, font y lang (listas con vista previa), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
            "réglages : site, theme, font et lang (listes avec aperçu), proxy, proxy_all, proxy_sites, firefox_profile, user_agent, save_dir, player_cmd, editor_cmd",
            "设置：site、theme、font 和 lang（带预览的列表）、proxy、proxy_all、proxy_sites、firefox_profile、user_agent、save_dir、player_cmd、editor_cmd",
        ],
    ),
    (
        "#chud: капча показана в окне chud: фигуры на картинке и 8 пронумерованных иконок",
        [
            "#chud: the captcha is shown in the chud window: shapes on the picture and 8 numbered icons",
            "#chud: Das Captcha wird im chud-Fenster angezeigt: Formen auf dem Bild und 8 nummerierte Symbole",
            "#chud: el captcha se muestra en la ventana de chud: figuras en la imagen y 8 iconos numerados",
            "#chud: le captcha est affiché dans la fenêtre chud : formes sur l'image et 8 icônes numérotées",
            "#chud: 验证码显示在 chud 窗口中：图片中的图形和 8 个带编号的图标",
        ],
    ),
    (
        "#chud: в строке :captcha вместо ? впишите номера иконок (1-8), подходящих к фигурам на картинке",
        [
            "#chud: on the :captcha line replace ? with the icon numbers (1-8) matching the shapes on the picture",
            "#chud: Ersetzen Sie in der Zeile :captcha die ? durch die Symbolnummern (1-8), die zu den Formen auf dem Bild passen",
            "#chud: en la línea :captcha sustituya ? por los números de icono (1-8) que coincidan con las figuras de la imagen",
            "#chud: sur la ligne :captcha remplacez ? par les numéros d'icône (1-8) correspondant aux formes de l'image",
            "#chud: 在 :captcha 行中把 ? 替换为与图片图形匹配的图标编号 (1-8)",
        ],
    ),
    (
        "#chud: если нужной фигуры нет среди иконок, впишите -1 (универсальный токен «нет»)",
        [
            "#chud: if a shape is not among the icons, write -1 (universal \"absent\" token)",
            "#chud: fehlt eine Form unter den Symbolen, schreiben Sie -1 (allgemeines Token für \"nicht vorhanden\")",
            "#chud: si una figura no está entre los iconos, escriba -1 (token universal de \"ausente\")",
            "#chud: si une forme n'est pas parmi les icônes, écrivez -1 (jeton universel « absent »)",
            "#chud: 如果某个图形不在图标中，请写 -1（通用的“缺失”标记）",
        ],
    ),
    (
        "#chud: порядок фигур не важен; :send отправит пост после проверки капчи",
        [
            "#chud: shape order does not matter; :send will post after the captcha is checked",
            "#chud: Die Reihenfolge der Formen ist egal; :send sendet den Beitrag nach der Captcha-Prüfung",
            "#chud: el orden de las figuras no importa; :send enviará la publicación tras comprobar el captcha",
            "#chud: l'ordre des formes n'a pas d'importance ; :send enverra le message après vérification du captcha",
            "#chud: 图形顺序无关；:send 会在验证验证码后发送帖子",
        ],
    ),
    (
        "капча (впишите номера в :captcha)",
        [
            "captcha (write the numbers on the :captcha line)",
            "Captcha (Nummern in :captcha eintragen)",
            "captcha (escriba los números en :captcha)",
            "captcha (indiquez les numéros dans :captcha)",
            "验证码（在 :captcha 行填写编号）",
        ],
    ),
    (
        "капча в файле: {line}",
        [
            "captcha in file: {line}",
            "Captcha in Datei: {line}",
            "captcha en el archivo: {line}",
            "captcha dans le fichier : {line}",
            "文件中的验证码：{line}",
        ],
    ),
    (
        "капча ещё не загружена, подождите",
        [
            "captcha is not loaded yet, please wait",
            "Captcha ist noch nicht geladen, bitte warten",
            "el captcha aún no está cargado, espere",
            "le captcha n'est pas encore chargé, veuillez patienter",
            "验证码尚未加载，请稍候",
        ],
    ),
    (
        "капча загружается…",
        [
            "loading captcha…",
            "Captcha wird geladen…",
            "cargando captcha…",
            "chargement du captcha…",
            "正在加载验证码…",
        ],
    ),
    (
        "капча загружена: впишите номера в файл и :send",
        [
            "captcha loaded: write the numbers into the file and :send",
            "Captcha geladen: Nummern in die Datei schreiben und :send",
            "captcha cargado: escriba los números en el archivo y :send",
            "captcha chargé : écrivez les numéros dans le fichier et :send",
            "验证码已加载：请把编号写入文件并 :send",
        ],
    ),
    (
        "капча не принята: {reason}; обновите строку :captcha и :send",
        [
            "captcha not accepted: {reason}; update the :captcha line and :send",
            "Captcha nicht akzeptiert: {reason}; aktualisieren Sie die Zeile :captcha und :send",
            "captcha no aceptado: {reason}; actualice la línea :captcha y :send",
            "captcha refusé : {reason} ; mettez à jour la ligne :captcha et :send",
            "验证码未被接受：{reason}；请更新 :captcha 行并 :send",
        ],
    ),
    (
        "капча обновлена: впишите новые номера в файл",
        [
            "captcha refreshed: write the new numbers into the file",
            "Captcha erneuert: schreiben Sie die neuen Nummern in die Datei",
            "captcha renovado: escriba los nuevos números en el archivo",
            "captcha renouvelé : écrivez les nouveaux numéros dans le fichier",
            "验证码已刷新：请把新的编号写入文件",
        ],
    ),
    (
        "капча: {error}",
        [
            "captcha: {error}",
            "Captcha: {error}",
            "captcha: {error}",
            "captcha : {error}",
            "验证码：{error}",
        ],
    ),
    (
        "капча: в строке :captcha нужно 4 токена (номера иконок 1-8 или -1)",
        [
            "captcha: the :captcha line needs 4 tokens (icon numbers 1-8 or -1)",
            "Captcha: Die Zeile :captcha braucht 4 Tokens (Symbolnummern 1-8 oder -1)",
            "captcha: la línea :captcha necesita 4 tokens (números de icono 1-8 o -1)",
            "captcha : la ligne :captcha demande 4 jetons (numéros d'icône 1-8 ou -1)",
            "验证码：:captcha 行需要 4 个标记（图标编号 1-8 或 -1）",
        ],
    ),
    (
        "капча: в строке :captcha нужно 4 токена, сейчас {n}",
        [
            "captcha: the :captcha line needs 4 tokens, currently {n}",
            "Captcha: Die Zeile :captcha braucht 4 Tokens, derzeit {n}",
            "captcha: la línea :captcha necesita 4 tokens, ahora hay {n}",
            "captcha : la ligne :captcha demande 4 jetons, actuellement {n}",
            "验证码：:captcha 行需要 4 个标记，目前为 {n}",
        ],
    ),
    (
        "капча: есть -1; запрашиваю новую капчу — обновите строку :captcha и :send",
        [
            "captcha: -1 present; requesting a new captcha — update the :captcha line and :send",
            "Captcha: -1 vorhanden; neue Captcha wird angefordert — Zeile :captcha und :send aktualisieren",
            "captcha: hay -1; solicitando un nuevo captcha — actualice la línea :captcha y :send",
            "captcha : -1 présent ; nouveau captcha demandé — mettez à jour la ligne :captcha et :send",
            "验证码：出现 -1；正在请求新验证码——请更新 :captcha 行并 :send",
        ],
    ),
    (
        "капча: замените ? в строке :captcha номерами иконок (1-8) или -1",
        [
            "captcha: replace ? on the :captcha line with icon numbers (1-8) or -1",
            "Captcha: Ersetzen Sie ? in der Zeile :captcha durch Symbolnummern (1-8) oder -1",
            "captcha: sustituya ? en la línea :captcha por números de icono (1-8) o -1",
            "captcha : remplacez ? dans la ligne :captcha par des numéros d'icône (1-8) ou -1",
            "验证码：请把 :captcha 行中的 ? 替换为图标编号 (1-8) 或 -1",
        ],
    ),
    (
        "капча: не выбрано ни одной иконки",
        [
            "captcha: no icon selected",
            "Captcha: kein Symbol ausgewählt",
            "captcha: no se ha seleccionado ningún icono",
            "captcha : aucune icône sélectionnée",
            "验证码：未选择任何图标",
        ],
    ),
    (
        "капча: нужен номер иконки от 1 до {max} или -1, а не {token}",
        [
            "captcha: expected an icon number from 1 to {max} or -1, not {token}",
            "Captcha: erwartet wird eine Symbolnummer von 1 bis {max} oder -1, nicht {token}",
            "captcha: se espera un número de icono de 1 a {max} o -1, no {token}",
            "captcha : il faut un numéro d'icône de 1 à {max} ou -1, pas {token}",
            "验证码：应为 1 到 {max} 的图标编号或 -1，而不是 {token}",
        ],
    ),
    (
        "не удалось отправить пост: {error}",
        [
            "failed to post: {error}",
            "Beitrag konnte nicht gesendet werden: {error}",
            "no se pudo enviar la publicación: {error}",
            "échec de l'envoi du message : {error}",
            "发送帖子失败：{error}",
        ],
    ),
    (
        "отправка постов пока поддерживается только на dvach и lainchan",
        [
            "posting is currently supported only on dvach and lainchan",
            "Beiträge senden wird derzeit nur auf dvach und lainchan unterstützt",
            "por ahora solo se puede publicar en dvach y lainchan",
            "l'envoi de messages n'est pris en charge que sur dvach et lainchan pour le moment",
            "目前仅支持在 dvach 和 lainchan 上发帖",
        ],
    ),
    (
        "отправлено: пост №{no}",
        [
            "posted: post #{no}",
            "Gesendet: Beitrag Nr. {no}",
            "enviado: publicación n.º {no}",
            "envoyé : message n° {no}",
            "已发送：帖子 #{no}",
        ],
    ),
    (
        "отправляю пост…",
        [
            "posting…",
            "Beitrag wird gesendet…",
            "enviando publicación…",
            "envoi du message…",
            "正在发送帖子…",
        ],
    ),
];

/// Translation of `key`; `Lang::Ru` returns the key itself, an unknown key
/// falls back to the key too.
pub fn tr(lang: Lang, key: &'static str) -> &'static str {
    if lang == Lang::Ru {
        return key;
    }
    let idx = lang.col() - 1;
    match TABLE.iter().find(|row| row.0 == key) {
        Some(row) => row.1[idx],
        None => key,
    }
}

/// Translate a template and substitute `{name}` arguments.
pub fn tf(lang: Lang, key: &'static str, args: &[(&str, &str)]) -> String {
    let mut s = tr(lang, key).to_string();
    for (name, val) in args {
        s = s.replace(&format!("{{{}}}", name), val);
    }
    s
}

/// Split a table key into words without a trailing placeholder, for cases
/// where the UI shows a key as a value (settings rows use their own labels).
pub fn keys() -> impl Iterator<Item = &'static str> {
    TABLE.iter().map(|r| r.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_is_complete() {
        for (ru, cols) in TABLE {
            assert!(!ru.is_empty());
            for c in cols {
                assert!(!c.is_empty(), "empty translation for {:?}", ru);
            }
        }
    }

    #[test]
    fn language_parsing() {
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse("ru_RU.UTF-8"), Some(Lang::Ru));
        assert_eq!(Lang::parse("Deutsch"), Some(Lang::De));
        assert_eq!(Lang::parse("zh-CN"), Some(Lang::Zh));
        assert_eq!(Lang::parse("klingon"), None);
        assert_eq!(Lang::parse(""), None);
        for l in LANGS {
            assert_eq!(Lang::parse(l.code()), Some(*l));
            assert_eq!(Lang::from_index(l.index()), *l);
        }
    }

    #[test]
    fn fallback_returns_key() {
        assert_eq!(tr(Lang::En, "no such key"), "no such key");
        assert_eq!(tr(Lang::Ru, "выход"), "выход");
        assert_eq!(tr(Lang::En, "выход"), "quit");
        assert_eq!(
            tf(Lang::En, "сохранено: {path}", &[("path", "/tmp/x.png")]),
            "saved: /tmp/x.png"
        );
    }

    /// Every literal passed to `tr`/`tf` in the UI must exist in the table.
    #[test]
    fn all_ui_keys_are_translated() {
        let src = include_str!("main.rs");
        let mut missing: Vec<&str> = Vec::new();
        for call in ["tr(lang, \"", "tf(lang, \""] {
            let mut rest = src;
            while let Some(i) = rest.find(call) {
                rest = &rest[i + call.len()..];
                if let Some(end) = rest.find('"') {
                    let key = &rest[..end];
                    if !TABLE.iter().any(|r| r.0 == key) {
                        missing.push(key);
                    }
                    rest = &rest[end..];
                }
            }
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "keys without translation: {:?}",
            missing
        );
        assert!(!keys().collect::<Vec<_>>().is_empty());
    }

    /// Status lines must be built through tr/tf, never with a bare format!.
    #[test]
    fn no_untranslated_status_format() {
        let src = include_str!("main.rs");
        let bad: Vec<&str> = src
            .lines()
            .filter(|l| {
                let l = l.trim();
                (l.starts_with("self.status = format!")
                    || l.starts_with("app.status = format!")
                    || l.starts_with("self.status = \"")
                    || l.starts_with("app.status = \""))
                    && !l.contains("tr(")
            })
            .collect();
        assert!(bad.is_empty(), "untranslated status lines: {:?}", bad);
    }

    /// Every Cyrillic string literal in the UI source must be a table key, so no
    /// hard-coded Russian text can slip past the translation layer.
    #[test]
    fn no_hardcoded_russian_outside_table() {
        let src = include_str!("main.rs");
        let bytes = src.as_bytes();
        let mut i = 0usize;
        let mut missing: Vec<String> = Vec::new();
        while i < bytes.len() {
            if bytes[i] != b'"' {
                i += 1;
                continue;
            }
            // skip character literals like '"'
            if i > 0 && bytes[i - 1] == b'\'' {
                i += 1;
                continue;
            }
            let start = i + 1;
            let mut j = start;
            while j < bytes.len() {
                if bytes[j] == b'\\' {
                    j += 2;
                    continue;
                }
                if bytes[j] == b'"' {
                    break;
                }
                j += 1;
            }
            let lit = &src[start..j.min(src.len())];
            if lit.chars().any(|c| ('\u{0400}'..='\u{04FF}').contains(&c)) {
                let raw = format!("\"{}\"", lit).replace("\"\"", "\"");
                let _ = raw;
                // compare against table keys after unescaping both sides the same way
                let known = TABLE.iter().any(|r| r.0 == lit || r.0 == unescape(lit));
                if !known && !["да", "вкл", "нет", "выкл"].contains(&lit) {
                    missing.push(lit.to_string());
                }
            }
            i = j + 1;
        }
        missing.sort();
        missing.dedup();
        assert!(
            missing.is_empty(),
            "hardcoded Russian literals not in the table: {:?}",
            missing
        );
    }

    fn unescape(s: &str) -> String {
        s.replace("\\n", "\n")
            .replace("\\t", "\t")
            .replace("\\\"", "\"")
    }
}
