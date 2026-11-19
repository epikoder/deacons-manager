<?php
/*
 * {{NAME}}: the Prep50 Books store, for a cPanel (PHP) host.
 *
 * Save this file as index.php in the folder the store should appear in, and put a second file at
 * thank-you/index.php (it only needs the one line the dashboard shows). Nothing in here needs editing.
 *
 * It also carries the page title, description, picture and icon a shared link (WhatsApp, Facebook) shows.
 *
 * The first visit downloads the store's files into the p50-store folder beside this file; after that
 * every visitor is served from this host. A small "hash" file next to the published store says when
 * the theme or the prices have changed, and when it does, the files are downloaded again. If the
 * download ever fails the last copy keeps working. If there never was one, the store is loaded
 * straight from where it is published, exactly like the pasted snippet.
 */

const P50_SITE = '{{SLUG}}';
const P50_SOURCE = '{{ROOT}}';   // where the store is published
const P50_EVERY = 120;            // seconds between looks for a newer version
const P50_FOLDER = 'p50-store';
const P50_ICON = '{{ICON}}';
const P50_IMAGE = '{{IMAGE}}';   // the picture a shared link (WhatsApp, Facebook) shows

/** Downloads a file; null unless it came back with a 200. */
function p50_get(string $url, int $timeout = 8): ?string
{
    $body = null;
    $code = 0;
    if (function_exists('curl_init')) {
        $c = curl_init($url);
        curl_setopt_array($c, [
            CURLOPT_RETURNTRANSFER => true,
            CURLOPT_FOLLOWLOCATION => true,
            CURLOPT_CONNECTTIMEOUT => 4,
            CURLOPT_TIMEOUT => $timeout,
            CURLOPT_ENCODING => '',
            CURLOPT_USERAGENT => 'prep50-store',
        ]);
        $got = curl_exec($c);
        $code = (int) curl_getinfo($c, CURLINFO_RESPONSE_CODE);
        $body = $got === false ? null : $got;
        unset($c);
    } elseif (ini_get('allow_url_fopen')) {
        $ctx = stream_context_create(['http' => ['timeout' => $timeout, 'ignore_errors' => true, 'header' => "User-Agent: prep50-store\r\n"]]);
        $got = @file_get_contents($url, false, $ctx);
        $head = function_exists('http_get_last_response_headers') ? http_get_last_response_headers() : ($http_response_header ?? null);
        if ($got !== false && isset($head[0]) && preg_match('#\s(\d{3})\s#', $head[0], $m)) {
            $code = (int) $m[1];
            $body = $got;
        }
    }
    if ($body === null || $code !== 200) {
        return null;
    }
    if (strncmp($body, "\x1f\x8b", 2) === 0 && function_exists('gzdecode')) {
        $plain = @gzdecode($body);
        $body = $plain === false ? null : $plain;
    }
    return $body;
}

/** Writes a file whole or not at all. */
function p50_put(string $path, string $body): bool
{
    $dir = dirname($path);
    if (!is_dir($dir) && !@mkdir($dir, 0755, true) && !is_dir($dir)) {
        return false;
    }
    $tmp = $path . '.' . getmypid() . '.tmp';
    if (@file_put_contents($tmp, $body) === false) {
        @unlink($tmp);
        return false;
    }
    if (!@rename($tmp, $path)) {
        @unlink($tmp);
        return false;
    }
    return true;
}

/** Keeps the saved copy up to date; returns true when a complete copy is on disk. */
function p50_sync(string $dir): bool
{
    $files = ['v1/loader.js', 'v1/store.js', 'v1/store.css', 'sites/' . P50_SITE . '.json'];
    $hashFile = $dir . '/sites/' . P50_SITE . '.hash';
    $stamp = $dir . '/.checked';

    $have = is_file($hashFile);
    foreach ($files as $f) {
        $have = $have && is_file($dir . '/' . $f);
    }
    if ($have && is_file($stamp) && time() - (int) @filemtime($stamp) < P50_EVERY) {
        return true;
    }
    if (!is_dir($dir) && !@mkdir($dir, 0755, true) && !is_dir($dir)) {
        return false;
    }
    // One visitor at a time does the downloading; the others carry on with what is saved.
    $lock = @fopen($dir . '/.lock', 'c');
    if (!$lock || !flock($lock, $have ? LOCK_EX | LOCK_NB : LOCK_EX)) {
        return $have;
    }
    if ($have && is_file($stamp) && time() - (int) @filemtime($stamp) < P50_EVERY) {
        return true;
    }
    @touch($stamp);

    $remote = p50_get(P50_SOURCE . 'sites/' . P50_SITE . '.hash', 5);
    $remote = $remote === null ? '' : trim($remote);
    if (!preg_match('/^[0-9a-f]{16,64}$/', $remote)) {
        return $have;             // can't tell: keep what we have
    }
    $mine = is_file($hashFile) ? trim((string) file_get_contents($hashFile)) : '';
    if ($have && $mine === $remote) {
        return true;
    }

    $got = [];
    foreach ($files as $f) {
        $body = p50_get(P50_SOURCE . $f . '?h=' . $remote);
        if ($body === null || $body === '') {
            return $have;
        }
        $got[$f] = $body;
    }
    if (json_decode($got['sites/' . P50_SITE . '.json'], true) === null) {
        return $have;
    }
    foreach ($got as $f => $body) {
        if (!p50_put($dir . '/' . $f, $body)) {
            return $have;
        }
    }
    p50_put($dir . '/.htaccess', "<IfModule mod_headers.c>\n<FilesMatch \"\\.(json|hash)$\">\nHeader set Cache-Control \"no-cache\"\n</FilesMatch>\n</IfModule>\n");
    return p50_put($hashFile, $remote);     // last, so a half-finished update is tried again
}

/** The address of this folder on the site, e.g. "" or "/shop". */
function p50_web_path(): string
{
    $root = realpath($_SERVER['DOCUMENT_ROOT'] ?? '');
    $here = realpath(__DIR__);
    if ($root && $here && strpos($here, $root) === 0) {
        return rtrim(str_replace('\\', '/', substr($here, strlen($root))), '/');
    }
    return rtrim(dirname($_SERVER['SCRIPT_NAME'] ?? '/'), '/');
}

function p50_e(string $s): string
{
    return htmlspecialchars($s, ENT_QUOTES, 'UTF-8');
}

$dir = __DIR__ . '/' . P50_FOLDER;
$saved = p50_sync($dir);
$title = '{{NAME}}';
$tagline = '';
if ($saved) {
    $v = substr(trim((string) @file_get_contents($dir . '/sites/' . P50_SITE . '.hash')), 0, 12);
    $loader = p50_web_path() . '/' . P50_FOLDER . '/v1/loader.js?v=' . $v;
    $site = json_decode((string) @file_get_contents($dir . '/sites/' . P50_SITE . '.json'), true);
    if (is_array($site)) {
        $title = !empty($site['name']) ? (string) $site['name'] : $title;
        $tagline = (string) ($site['vars']['tagline'] ?? '');
    }
} else {
    $loader = P50_SOURCE . 'v1/loader.js';
}
$name = $title;
$path = strtok($_SERVER['REQUEST_URI'] ?? '/', '?');
if (basename(rtrim((string) $path, '/')) === 'thank-you') {
    $title = 'Thank you | ' . $title;
}
$https = (!empty($_SERVER['HTTPS']) && $_SERVER['HTTPS'] !== 'off') || ($_SERVER['HTTP_X_FORWARDED_PROTO'] ?? '') === 'https';
$url = ($https ? 'https' : 'http') . '://' . ($_SERVER['HTTP_HOST'] ?? '') . $path;
$desc = trim($tagline) !== '' ? trim($tagline) : $name . ': Prep50 past questions for WAEC, NECO and JAMB.';
$fallback = <<<'HTML'
{{FALLBACK}}
HTML;

header('Content-Type: text/html; charset=utf-8');
header('Cache-Control: no-cache');
?>
<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title><?= p50_e($title) ?></title>
<meta name="description" content="<?= p50_e($desc) ?>">
<link rel="icon" type="image/png" href="<?= p50_e(P50_ICON) ?>">
<link rel="apple-touch-icon" href="<?= p50_e(P50_ICON) ?>">
<meta property="og:type" content="website">
<meta property="og:site_name" content="<?= p50_e($name) ?>">
<meta property="og:title" content="<?= p50_e($title) ?>">
<meta property="og:description" content="<?= p50_e($desc) ?>">
<meta property="og:url" content="<?= p50_e($url) ?>">
<meta property="og:image" content="<?= p50_e(P50_IMAGE) ?>">
<meta property="og:image:width" content="900">
<meta property="og:image:height" content="545">
<meta property="og:image:alt" content="Prep50 past questions books for WAEC, NECO and JAMB">
<meta property="og:locale" content="en_NG">
<meta name="twitter:card" content="summary_large_image">
<meta name="twitter:title" content="<?= p50_e($title) ?>">
<meta name="twitter:description" content="<?= p50_e($desc) ?>">
<meta name="twitter:image" content="<?= p50_e(P50_IMAGE) ?>">
<style>html,body{margin:0}</style>
</head>
<body>
<div id="prep50-store"><p style="font:16px system-ui,sans-serif;text-align:center;padding:48px 16px"><?= $fallback ?></p></div>
<script src="<?= p50_e($loader) ?>" data-site="<?= P50_SITE ?>"></script>
</body>
</html>
