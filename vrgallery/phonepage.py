"""The phone's web app (served by phoneweb.py): one page, its own CSS, icons and
script, nothing fetched from outside.

Built like a phone app rather than a web page: a tab bar at the bottom (Home,
Photos, Worlds, People, Albums), a bar on top with back and search, views that
stack and keep their scroll when you come back to them, and a viewer that grows
out of the tile you tapped -- pinch and double-tap to zoom, swipe to page, pull
down to close, pull up for the details, a slideshow, downloads. A long press on
a photo starts a selection that downloads as one ZIP.

It follows the look on the PC: Modern, or Cyber with OrbitOverlay's HUD --
yellow tags typing themselves in, cut corners, the grid, a scan line on arrival.

Every name on it comes from VRChat's logs (worlds, players), so the script only
ever sets text: no HTML is built from data anywhere in it.
"""

PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover">
<meta name="theme-color" content="__BG__">
<meta name="mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-capable" content="yes">
<meta name="apple-mobile-web-app-status-bar-style" content="black-translucent">
<link rel="manifest" href="/manifest.webmanifest">
<link rel="icon" href="/icon.png">
<link rel="apple-touch-icon" href="/icon.png">
<title>__NAME__</title>
<style>
:root{/*VARS*/;--bar:56px;--tabs:62px;--top:env(safe-area-inset-top);--bot:env(safe-area-inset-bottom);
  --soft:color-mix(in srgb,var(--c_accent) 18%,transparent);--line:var(--c_border);--r:14px;--rt:8px;
  --ui:system-ui,-apple-system,"Segoe UI",Roboto,sans-serif;--mono:ui-monospace,"Cascadia Mono",Consolas,monospace}
.cyber{--r:0px;--rt:0px;--ui:"Bahnschrift","Roboto Condensed","Arial Narrow",system-ui,sans-serif}
*{box-sizing:border-box;-webkit-tap-highlight-color:transparent}
html{background:var(--c_bg);touch-action:manipulation}
body::before{content:"";position:fixed;inset:0;z-index:-1;pointer-events:none;will-change:transform}
img{-webkit-touch-callout:none;-webkit-user-drag:none}
body{margin:0;min-height:100vh;color:var(--c_text);font:15px/1.35 var(--ui);background:var(--c_bg);
  padding:calc(var(--bar) + var(--top)) 0 calc(var(--tabs) + var(--bot));overscroll-behavior-y:contain}
body.cyber{font-stretch:condensed}
body.cyber::before{background:
  linear-gradient(rgba(255,255,255,.028) 1px,transparent 1px) 0 0/32px 32px,
  linear-gradient(90deg,rgba(255,255,255,.028) 1px,transparent 1px) 0 0/32px 32px,
  radial-gradient(120% 60% at 100% 0,rgba(125,232,238,.12),transparent 60%),
  radial-gradient(90% 50% at 0 100%,rgba(236,94,82,.09),transparent 60%)}
button{font:inherit;color:inherit}
.ic{fill:none;stroke:currentColor;stroke-width:2;stroke-linecap:round;stroke-linejoin:round;flex:none}
.cyber .ic{stroke-linecap:square;stroke-linejoin:miter}
.ic.fill{fill:currentColor}
[hidden]{display:none!important}

/* ---------- the bars ---------- */
#bar{position:fixed;inset:0 0 auto;z-index:30;height:calc(var(--bar) + var(--top));padding:var(--top) 6px 0;
  display:flex;align-items:center;gap:4px;background:color-mix(in srgb,var(--c_bg) 82%,transparent);
  -webkit-backdrop-filter:blur(18px) saturate(1.4);backdrop-filter:blur(18px) saturate(1.4);border-bottom:1px solid var(--line)}
.cyber #bar{background:color-mix(in srgb,var(--c_bg) 92%,transparent)}
.cyber #bar::after{content:"";position:absolute;left:0;bottom:-1px;width:64px;height:2px;background:var(--c_tag)}
.ib{width:44px;height:44px;display:grid;place-items:center;border:0;background:none;border-radius:12px;color:var(--c_text)}
.ib:active{background:var(--c_surface2)}
.ttl{flex:1;min-width:0;padding-left:8px}
.ttl h1{margin:0;font-size:19px;font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cyber .ttl h1{font-size:22px;letter-spacing:.3px}
.ttl span{display:block;color:var(--c_dim);font-size:12px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.cyber .ttl span{font:11px var(--mono);letter-spacing:.3px}
#back:not([hidden])+.ttl{padding-left:0}
#tabs{position:fixed;inset:auto 0 0;z-index:30;height:calc(var(--tabs) + var(--bot));padding-bottom:var(--bot);display:flex;
  background:color-mix(in srgb,var(--c_bg) 86%,transparent);-webkit-backdrop-filter:blur(18px) saturate(1.4);backdrop-filter:blur(18px) saturate(1.4);
  border-top:1px solid var(--line)}
#tabs button{flex:1;border:0;background:none;color:var(--c_dim);display:flex;flex-direction:column;align-items:center;justify-content:center;
  gap:3px;font-size:11px;font-weight:600;position:relative}
#tabs button.on{color:var(--c_accent)}
#tabs button.on::before{content:"";position:absolute;top:0;left:30%;right:30%;height:3px;border-radius:0 0 3px 3px;background:var(--c_accent)}
.cyber #tabs button{font:600 10px var(--mono);letter-spacing:.5px;text-transform:uppercase}
.cyber #tabs button.on::before{border-radius:0;left:22%;right:22%}

/* ---------- views ---------- */
.view{padding:10px 10px 24px;animation:viewin .22s ease-out}
@keyframes viewin{from{opacity:0;transform:translateY(8px)}to{opacity:1;transform:none}}
.sec{display:flex;align-items:center;gap:10px;margin:20px 2px 10px}
.sec h2{margin:0;font-size:13px;font-weight:700;letter-spacing:1px;text-transform:uppercase;color:var(--c_dim)}
.sec .more{margin-left:auto;border:0;background:none;color:var(--c_accent);font-weight:600;font-size:13px;padding:6px}
.cyber .sec h2,.cyber .tag{display:inline-block;background:var(--c_tag);color:var(--c_ink);font:700 11px var(--mono);letter-spacing:.6px;
  padding:3px 16px 3px 7px;clip-path:polygon(0 0,100% 0,calc(100% - 8px) 100%,0 100%);animation:tagin .45s steps(14) both}
@keyframes tagin{from{clip-path:polygon(0 0,0 0,0 100%,0 100%)}to{clip-path:polygon(0 0,100% 0,calc(100% - 8px) 100%,0 100%)}}

/* home */
.hero{position:relative;display:block;width:100%;border:0;padding:0;border-radius:calc(var(--r) + 4px);overflow:hidden;aspect-ratio:16/10;
  background:var(--c_surface2);color:#fff;text-align:left}
.cyber .hero{clip-path:polygon(10px 0,100% 0,100% calc(100% - 20px),calc(100% - 20px) 100%,0 100%,0 10px)}
.hero img{width:100%;height:100%;object-fit:cover;display:block}
.hero .cap{position:absolute;inset:auto 0 0;padding:44px 16px 14px;background:linear-gradient(transparent,rgba(0,0,0,.78))}
.hero .cap small{display:block;font-size:11px;letter-spacing:1px;text-transform:uppercase;opacity:.8}
.hero .cap b{display:block;font-size:22px;line-height:1.15;margin-top:2px}
.hero .cap span{font-size:13px;opacity:.85}
.cyber .hero .cap small{font:11px var(--mono);color:var(--c_tag);opacity:1}
.stats{display:grid;grid-template-columns:repeat(4,1fr);gap:8px;margin-top:10px}
.stat{background:var(--c_surface);border:1px solid var(--line);border-radius:var(--r);padding:10px 8px;text-align:center}
.cyber .stat{border-color:var(--c_edge);clip-path:polygon(4px 0,100% 0,100% calc(100% - 8px),calc(100% - 8px) 100%,0 100%,0 4px)}
.stat b{display:block;font-size:19px;font-weight:700}
.cyber .stat b{font-size:22px}
.stat span{color:var(--c_dim);font-size:11px}
.cyber .stat span{font:10px var(--mono);text-transform:uppercase}
.strip{display:flex;gap:10px;overflow-x:auto;scroll-snap-type:x mandatory;padding:2px 2px 6px;margin:0 -10px;padding-left:12px;padding-right:12px;scrollbar-width:none}
.strip::-webkit-scrollbar{display:none}
.mini{flex:none;width:44%;max-width:210px;scroll-snap-align:start;border:0;padding:0;background:none;text-align:left}
.mini .im{position:relative;aspect-ratio:4/3;border-radius:var(--r);overflow:hidden;background:var(--c_surface2)}
.cyber .mini .im{clip-path:polygon(5px 0,100% 0,100% calc(100% - 11px),calc(100% - 11px) 100%,0 100%,0 5px)}
.mini img{width:100%;height:100%;object-fit:cover;display:block}
.mini .badge{position:absolute;left:8px;top:8px;background:rgba(0,0,0,.6);color:#fff;font-size:11px;font-weight:700;padding:3px 8px;border-radius:20px}
.cyber .mini .badge{background:var(--c_tag);color:var(--c_ink);border-radius:0;font-family:var(--mono)}
.mini b{display:block;margin-top:6px;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.mini span{color:var(--c_dim);font-size:12px}
.faces{display:flex;gap:14px;overflow-x:auto;margin:0 -10px;padding:2px 12px 6px;scrollbar-width:none}
.faces::-webkit-scrollbar{display:none}
.face{flex:none;width:68px;border:0;background:none;padding:0;text-align:center}
.face .im{width:64px;height:64px;margin:0 auto;border-radius:50%;overflow:hidden;background:var(--c_surface2);border:2px solid var(--line)}
.cyber .face .im{border-radius:0;border-color:var(--c_edge);clip-path:polygon(6px 0,100% 0,100% calc(100% - 10px),calc(100% - 10px) 100%,0 100%,0 6px)}
.face img{width:100%;height:100%;object-fit:cover}
.face b{display:block;font-size:12px;margin-top:5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.wide{display:flex;align-items:center;justify-content:center;gap:8px;width:100%;margin-top:14px;padding:13px;border:1px solid var(--line);
  border-radius:var(--r);background:var(--c_surface);font-weight:700;color:var(--c_text)}
.cyber .wide{border-color:var(--c_accent);color:var(--c_accent);clip-path:polygon(0 0,100% 0,100% calc(100% - 10px),calc(100% - 10px) 100%,0 100%)}

/* photo lists */
.seg{display:flex;background:var(--c_surface);border:1px solid var(--line);border-radius:12px;padding:3px;margin:2px 0 6px}
.seg button{flex:1;border:0;background:none;padding:8px 4px;border-radius:9px;color:var(--c_dim);font-weight:600;font-size:13px}
.seg button.on{background:var(--soft);color:var(--c_text)}
.cyber .seg{border-radius:0}.cyber .seg button{border-radius:0;font:600 12px var(--mono);text-transform:uppercase}
.cyber .seg button.on{background:var(--c_accent);color:var(--c_ink)}
.day{position:sticky;top:calc(var(--bar) + var(--top));z-index:5;display:flex;align-items:center;gap:8px;padding:9px 2px 7px;margin:0 -2px;
  background:linear-gradient(var(--c_bg) 75%,transparent)}
.day b{font-size:14px;font-weight:700}
.day i{flex:1;height:1px;background:var(--line)}
.day span{color:var(--c_dim);font-size:12px}
.cyber .day{background:linear-gradient(color-mix(in srgb,var(--c_bg) 94%,transparent) 75%,transparent)}
.cyber .day b{background:var(--c_tag);color:var(--c_ink);font:700 11px var(--mono);text-transform:uppercase;padding:3px 16px 3px 7px;
  clip-path:polygon(0 0,100% 0,calc(100% - 8px) 100%,0 100%);animation:tagin .45s steps(16) both}
.cyber .day span{font:11px var(--mono)}
.dg{content-visibility:auto;contain-intrinsic-size:auto 420px}
.grid{display:grid;grid-template-columns:repeat(var(--cols,3),1fr);gap:3px;margin-bottom:6px}
.tile{position:relative;aspect-ratio:1;border:0;padding:0;background:var(--c_surface2);overflow:hidden;border-radius:var(--rt);
  -webkit-touch-callout:none;user-select:none;-webkit-user-select:none}
.cyber .tile{clip-path:polygon(3px 0,100% 0,100% calc(100% - 9px),calc(100% - 9px) 100%,0 100%,0 3px)}
.tile img{width:100%;height:100%;object-fit:cover;display:block;opacity:0;transition:opacity .25s,transform .2s;pointer-events:none}
.tile.ok img{opacity:1}
.tile:active img{transform:scale(.96)}
.tile .star{position:absolute;right:5px;top:5px;color:var(--c_star);filter:drop-shadow(0 1px 2px #000)}
.tile.video{display:grid;place-items:center;color:var(--c_dim)}
.tile .chk{position:absolute;left:6px;top:6px;width:22px;height:22px;border-radius:50%;border:2px solid #fff;background:rgba(0,0,0,.3);display:none}
.selecting .tile .chk{display:block}
.tile.sel .chk{background:var(--c_accent);border-color:var(--c_accent)}
.tile.sel .chk::after{content:"";position:absolute;left:6px;top:2px;width:5px;height:10px;border:solid var(--c_ink);border-width:0 2px 2px 0;transform:rotate(45deg)}
.tile.sel img{transform:scale(.88)}
.cyber .tile.sel{outline:2px solid var(--c_accent);outline-offset:-2px}
.sentinel{height:80px}
.banner{position:relative;margin:-10px -10px 12px;height:150px;overflow:hidden;background:var(--c_surface2)}
.banner img{width:100%;height:100%;object-fit:cover;filter:blur(2px) brightness(.55);transform:scale(1.06)}
.banner div{position:absolute;inset:auto 0 0;padding:14px 16px;background:linear-gradient(transparent,rgba(0,0,0,.7))}
.banner b{display:block;font-size:22px;color:#fff;line-height:1.15}
.banner span{color:#ddd;font-size:13px}
.cyber .banner{clip-path:polygon(0 0,100% 0,100% calc(100% - 16px),calc(100% - 16px) 100%,0 100%)}
.cyber .banner span{font:12px var(--mono);color:var(--c_tag)}

/* card grids: worlds, people, albums, months */
.filter{width:100%;padding:11px 14px;border-radius:12px;border:1px solid var(--line);background:var(--c_surface);color:var(--c_text);font:inherit;margin:2px 0 10px}
.filter:focus{outline:none;border-color:var(--c_accent)}
.cyber .filter{border-radius:0}
.cards{display:grid;grid-template-columns:repeat(auto-fill,minmax(155px,1fr));gap:10px}
.card{border:1px solid var(--line);padding:0;background:var(--c_surface);text-align:left;border-radius:var(--r);overflow:hidden}
.cyber .card{border-color:var(--c_edge);clip-path:polygon(5px 0,100% 0,100% calc(100% - 11px),calc(100% - 11px) 100%,0 100%,0 5px)}
.card .im{aspect-ratio:16/10;background:var(--c_surface2)}
.card img{width:100%;height:100%;object-fit:cover;display:block}
.card div.t{padding:8px 10px 10px}
.card b{display:block;font-size:14px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.card span{color:var(--c_dim);font-size:12px}
.cards.round .im{aspect-ratio:1}
.yr{margin:18px 2px 8px;font-size:20px;font-weight:800}
.cyber .yr{font-size:24px}
.empty{color:var(--c_dim);text-align:center;padding:60px 24px}
.empty b{display:block;color:var(--c_text);font-size:17px;margin-bottom:6px}
.skel{background:linear-gradient(90deg,var(--c_surface2) 0,var(--c_surface) 40%,var(--c_surface2) 80%);background-size:200% 100%;animation:shim 1.2s infinite}
@keyframes shim{from{background-position:100% 0}to{background-position:-100% 0}}

/* selection bar */
#selbar{position:fixed;inset:auto 0 0;z-index:35;padding:10px 12px calc(10px + var(--bot));display:flex;gap:8px;align-items:center;
  background:var(--c_surface);border-top:1px solid var(--line);transform:translateY(110%);transition:transform .2s}
.selecting #selbar{transform:none}
#selbar b{flex:1;white-space:nowrap}
#selbar .ib{flex:none}
.tile.gone{display:none}
#vFav.on{color:var(--c_star)}
.rate{display:flex;gap:4px}
.rate button{border:0;background:none;color:var(--c_dim);padding:4px 2px}
.rate button.on{color:var(--c_star)}
.btn.danger{background:color-mix(in srgb,#ff5a5a 18%,transparent);color:#ff7a7a;outline:1px solid color-mix(in srgb,#ff5a5a 45%,transparent)}
.acts.three{grid-template-columns:1fr 1fr}
.acts .btn.wide2{grid-column:1/-1}
.alist{display:flex;flex-direction:column;gap:6px;margin:12px 0}
.alist button{display:flex;align-items:center;gap:10px;border:1px solid var(--line);background:var(--c_surface2);color:var(--c_text);
  border-radius:12px;padding:10px 12px;text-align:left;font-weight:600}
.alist button span{margin-left:auto;color:var(--c_dim);font-weight:500;font-size:12px}
.alist button.in{border-color:var(--c_accent)}
.cyber .alist button{border-radius:0}
.btn{display:inline-flex;align-items:center;justify-content:center;gap:7px;border:0;border-radius:11px;padding:11px 14px;font-weight:700;
  background:var(--c_accent);color:var(--c_ink);text-decoration:none;white-space:nowrap}
.btn.ghost{background:var(--c_surface2);color:var(--c_text)}
.cyber .btn{border-radius:0;clip-path:polygon(0 0,100% 0,100% calc(100% - 8px),calc(100% - 8px) 100%,0 100%)}
.cyber .btn.ghost{background:rgba(255,255,255,.06);outline:1px solid var(--c_edge);outline-offset:-1px}

/* ---------- viewer ---------- */
#viewer{position:fixed;inset:0;z-index:50;display:none;touch-action:none;color:#fff}
#viewer.open{display:block}
#vbg{position:absolute;inset:0;background:#000;opacity:0;transition:opacity .22s}
#viewer.open #vbg{opacity:1}
#vstage{position:absolute;inset:0;overflow:hidden;display:grid;place-items:center}
#vimg,#vvid{max-width:100%;max-height:100%;object-fit:contain;transform-origin:50% 50%;will-change:transform;user-select:none;-webkit-user-drag:none}
#vvid{width:100%}
.vbar{position:absolute;left:0;right:0;display:flex;align-items:center;gap:6px;padding:8px 8px;transition:opacity .2s,transform .2s;z-index:2}
.vbar.top{top:0;padding-top:calc(8px + var(--top));background:linear-gradient(rgba(0,0,0,.65),transparent)}
.vbar.bottom{bottom:0;padding:24px 12px calc(12px + var(--bot));background:linear-gradient(transparent,rgba(0,0,0,.75))}
#viewer.bare .vbar{opacity:0;pointer-events:none}
#viewer .ib{color:#fff}
#viewer .ib:active{background:rgba(255,255,255,.14)}
#vcount{flex:1;text-align:center;font-size:13px;opacity:.85}
.cyber #vcount{font:12px var(--mono);color:var(--c_tag)}
.vmeta{flex:1;min-width:0}
.vmeta b{display:block;font-size:16px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.vmeta span{font-size:12px;opacity:.8}
.cyber .vmeta span{font:11px var(--mono)}
.hud{position:absolute;inset:calc(64px + var(--top)) 14px calc(90px + var(--bot));pointer-events:none;display:none}
.cyber .hud{display:block}
.hud i{position:absolute;width:22px;height:22px;border-color:var(--c_accent);border-style:solid;opacity:.75}
.hud i:nth-child(1){top:0;right:0;border-width:2px 2px 0 0}.hud i:nth-child(2){bottom:0;left:0;border-width:0 0 2px 2px}
#viewer.bare .hud{opacity:0}
#viewer.zoomed .hud{opacity:0}
.vnav{display:none}
.vid .vnav{display:grid}

/* details sheet */
#sheet{position:fixed;inset:auto 0 0;z-index:60;max-height:78vh;overflow:auto;background:var(--c_surface);border-radius:20px 20px 0 0;
  padding:8px 16px calc(18px + var(--bot));transform:translateY(105%);transition:transform .25s cubic-bezier(.2,.8,.2,1);border-top:1px solid var(--line)}
.cyber #sheet{border-radius:0;border-top:2px solid var(--c_tag)}
#sheet.open{transform:none}
#sheet .grab{width:40px;height:5px;border-radius:3px;background:var(--line);margin:4px auto 12px}
#sheet h3{margin:0 0 2px;font-size:19px}
#sheet .when{color:var(--c_dim);font-size:13px}
.kv{display:grid;grid-template-columns:auto 1fr;gap:6px 14px;margin:14px 0;font-size:14px}
.kv dt{color:var(--c_dim)}.kv dd{margin:0;min-width:0;overflow-wrap:anywhere}
.cyber .kv dt{font:11px var(--mono);text-transform:uppercase;padding-top:3px}
.chips{display:flex;flex-wrap:wrap;gap:6px}
.chip{border:1px solid var(--line);background:var(--c_surface2);border-radius:20px;padding:6px 12px;font-size:13px;color:var(--c_text)}
.cyber .chip{border-radius:0;border-color:var(--c_edge)}
.chip.on{border-color:var(--c_accent);color:var(--c_accent)}
.acts{display:grid;grid-template-columns:1fr 1fr;gap:8px;margin-top:14px}
.acts .btn{padding:12px 8px}
#scrim{position:fixed;inset:0;z-index:55;background:rgba(0,0,0,.45);display:none}
#scrim.open{display:block}

/* search */
#search{position:fixed;inset:0;z-index:40;background:var(--c_bg);display:none;padding:calc(10px + var(--top)) 10px calc(20px + var(--bot));overflow:auto}
#search.open{display:block}
.srow{display:flex;gap:6px;align-items:center;position:sticky;top:0;background:var(--c_bg);padding-bottom:8px;z-index:2}
.srow input{flex:1;padding:12px 14px;border-radius:12px;border:1px solid var(--c_accent);background:var(--c_surface);color:var(--c_text);font:inherit;font-size:16px}
.srow input:focus{outline:none}
.cyber .srow input{border-radius:0}

/* toast, boot */
#toast{position:fixed;left:50%;bottom:calc(var(--tabs) + var(--bot) + 14px);z-index:70;transform:translate(-50%,20px);opacity:0;pointer-events:none;
  background:var(--c_surface2);border:1px solid var(--line);color:var(--c_text);padding:10px 16px;border-radius:12px;font-size:14px;max-width:88vw;
  transition:opacity .2s,transform .2s;box-shadow:0 8px 30px rgba(0,0,0,.4)}
#toast.on{opacity:1;transform:translate(-50%,0)}
.cyber #toast{border-radius:0;border-color:var(--c_accent);font-family:var(--mono);font-size:12px}
#boot{position:fixed;inset:0;z-index:100;background:var(--c_bg);display:none;pointer-events:none}
.cyber #boot.run{display:block;animation:bootout .2s .75s forwards}
#boot::before{content:"";position:absolute;left:0;right:0;height:2px;top:0;background:var(--c_accent);box-shadow:0 0 18px 4px color-mix(in srgb,var(--c_accent) 45%,transparent);
  animation:scan .7s cubic-bezier(.3,.6,.3,1) forwards}
#boot span{position:absolute;left:50%;top:50%;transform:translate(-50%,-50%);background:var(--c_tag);color:var(--c_ink);font:700 12px var(--mono);
  padding:4px 18px 4px 8px;clip-path:polygon(0 0,100% 0,calc(100% - 8px) 100%,0 100%);white-space:nowrap;animation:tagin .5s steps(26) both}
@keyframes scan{from{top:0}to{top:100%}}
@keyframes bootout{to{opacity:0}}
/* ---------- Liquid Glass: iOS 26's material, as near as a web page gets ----------
   A page cannot have the real lensing (Safari runs no SVG filters behind
   content), so the glass is built from what Safari does: a heavy blur with
   the colours pushed up behind it, a bright rim along the top edge, a sheen
   across it and a soft shadow under it. It is kept to the few things that
   float -- bars, buttons, sheets -- so scrolling a wall of photos stays smooth. */
.glass{--r:22px;--rt:12px;--line:rgba(255,255,255,.12);--c_surface:rgba(255,255,255,.065);--c_surface2:rgba(255,255,255,.09);
  --ui:-apple-system,"SF Pro Text","SF Pro Display",system-ui,sans-serif;--tabs:84px;--soft:rgba(255,255,255,.17)}
body.glass{background:#06070c}
body.glass::before{background:radial-gradient(75% 45% at 8% -5%,rgba(86,128,255,.30),transparent 70%),
  radial-gradient(60% 40% at 105% 32%,rgba(178,92,255,.22),transparent 70%),
  radial-gradient(80% 50% at 35% 108%,rgba(38,196,214,.20),transparent 70%)}
.glass #tabs,.glass #selbar,.glass #toast,.glass #bar .ib,.glass #viewer .ib,.glass .seg,.glass .wide,.glass #sheet,.glass .btn.ghost{
  background:linear-gradient(135deg,rgba(255,255,255,.17),rgba(255,255,255,.045) 42%,rgba(255,255,255,.09));
  -webkit-backdrop-filter:blur(22px) saturate(185%);backdrop-filter:blur(22px) saturate(185%);
  border:1px solid rgba(255,255,255,.17);
  box-shadow:inset 0 1px 0 rgba(255,255,255,.38),inset 0 -1px 0 rgba(255,255,255,.07),0 10px 30px rgba(0,0,0,.38)}
.glass #bar{background:linear-gradient(rgba(6,7,12,.88),rgba(6,7,12,.55) 70%,rgba(6,7,12,0));-webkit-backdrop-filter:none;backdrop-filter:none;border:0}
.glass #bar::after{display:none}
.glass #bar .ib{width:40px;height:40px;border-radius:50%;margin:0 3px;color:#fff}
.glass .ttl h1{font-size:20px;letter-spacing:-.2px;text-shadow:0 1px 8px rgba(0,0,0,.6)}
.glass #tabs{inset:auto 14px calc(10px + var(--bot)) 14px;height:64px;padding:0 6px;border-radius:32px;overflow:hidden}
.glass #tabs button{z-index:1;color:rgba(255,255,255,.62);font-size:10.5px;letter-spacing:.1px}
.glass #tabs button.on{color:#fff}
.glass #tabs button.on::before{display:none}
#tabpill{display:none}
.glass #tabpill{display:block;position:absolute;top:6px;bottom:6px;left:0;border-radius:26px;background:rgba(255,255,255,.17);
  box-shadow:inset 0 1px 0 rgba(255,255,255,.4),0 2px 10px rgba(0,0,0,.2);transition:transform .45s cubic-bezier(.3,1.35,.45,1),width .3s}
.glass body,body.glass{padding-bottom:calc(var(--tabs) + var(--bot) + 10px)}
.glass .view{padding-top:6px}
.glass .day{background:none;padding:8px 0 6px}
.glass .day i,.glass .day span{display:none}
.glass .day b{font-size:13px;font-weight:600;padding:5px 13px;border-radius:16px;color:#fff;
  background:linear-gradient(135deg,rgba(64,68,86,.92),rgba(30,32,44,.9));border:1px solid rgba(255,255,255,.16);
  box-shadow:inset 0 1px 0 rgba(255,255,255,.3),0 6px 18px rgba(0,0,0,.35)}
.glass .seg{border-radius:20px;padding:4px}
.glass .seg button{border-radius:16px;color:rgba(255,255,255,.7)}
.glass .seg button.on{background:rgba(255,255,255,.2);color:#fff;box-shadow:inset 0 1px 0 rgba(255,255,255,.35)}
.glass .hero{border-radius:28px;box-shadow:0 18px 40px rgba(0,0,0,.45)}
.glass .stat,.glass .card,.glass .filter{border-color:rgba(255,255,255,.1);box-shadow:inset 0 1px 0 rgba(255,255,255,.08)}
.glass .stat{border-radius:20px}
.glass .card{border-radius:22px}
.glass .mini .im{border-radius:20px}
.glass .filter{border-radius:20px}
.glass .wide{border-radius:24px;color:#fff}
.glass .tile{border-radius:10px}
.glass #selbar{inset:auto 14px calc(10px + var(--bot)) 14px;border-radius:32px;padding:8px 8px 8px 6px}
.glass #selbar{transform:translateY(calc(100% + 40px))}
.glass.selecting #selbar{transform:none}
.glass .btn{border-radius:22px}
.glass #toast{border-radius:22px;bottom:calc(var(--tabs) + var(--bot) + 18px);color:#fff}
.glass #sheet{background:rgba(22,24,33,.66);border-radius:30px 30px 0 0;border-bottom:0}
.glass #sheet .grab{background:rgba(255,255,255,.35)}
.glass .chip{border-radius:20px;background:rgba(255,255,255,.08);border-color:rgba(255,255,255,.14)}
.glass .vbar.top,.glass .vbar.bottom{background:none}
.glass #viewer .ib{width:42px;height:42px;border-radius:50%}
.glass .vmeta{padding:8px 14px;border-radius:22px;background:rgba(0,0,0,.28);-webkit-backdrop-filter:blur(18px) saturate(160%);backdrop-filter:blur(18px) saturate(160%);
  border:1px solid rgba(255,255,255,.12)}
.glass #vcount{flex:none;margin:0 auto;padding:6px 12px;border-radius:16px;background:rgba(0,0,0,.28);-webkit-backdrop-filter:blur(18px);backdrop-filter:blur(18px)}
.glass .opts .chip.on{background:rgba(255,255,255,.22);color:#fff;border-color:rgba(255,255,255,.4)}
.opts{display:flex;flex-wrap:wrap;gap:8px;margin:8px 0 16px}
.opts .chip{padding:9px 14px;font-size:14px}
.opt-h{color:var(--c_dim);font-size:12px;letter-spacing:.8px;text-transform:uppercase;margin-top:12px}
/* ---------- Apple's motion, with the glass ----------
   Springs rather than curves: a quick start, a touch of overshoot, a soft
   settle -- iOS's default spring, sampled into linear() where the browser
   has it (Safari 17.2+), a near cubic where it does not. */
:root{--spring:cubic-bezier(.2,.9,.25,1.08)}
@supports (transition-timing-function:linear(0,1)){:root{--spring:linear(0,.006,.025 2.8%,.101 6.1%,.539 18.9%,.721 25.3%,.849 31.5%,
  .937 38.1%,.968 41.8%,.991 45.7%,1.006 50.1%,1.015 55%,1.017 63.9%,1.001 85.9%,1)}}
.glass .view{animation:fadein .2s ease-out}
.glass .view.in-push{animation:pushin .42s var(--spring) both}
.glass .view.in-pop{animation:popin .38s var(--spring) both}
@keyframes fadein{from{opacity:0}to{opacity:1}}
@keyframes pushin{from{transform:translateX(38%);opacity:.35}to{transform:none;opacity:1}}
@keyframes popin{from{transform:translateX(-24%);opacity:.55}to{transform:none;opacity:1}}
.glass #tabpill{transition:transform .55s var(--spring),width .4s var(--spring)}
.glass #sheet{transition:transform .55s var(--spring)}
.glass #scrim{animation:fadein .25s}
.glass #search.open{animation:searchin .4s var(--spring)}
@keyframes searchin{from{opacity:0;transform:translateY(-12px) scale(.985)}to{opacity:1;transform:none}}
.glass #toast{transition:opacity .25s,transform .5s var(--spring)}
.glass #selbar{transition:transform .5s var(--spring)}
.glass .tile img{transition:opacity .3s,transform .45s var(--spring)}
.glass .card,.glass .mini,.glass .hero,.glass .stat,.glass .wide,.glass .face,.glass .chip,.glass .btn,.glass .seg button,
.glass .ib,.glass #tabs button{transition:transform .5s var(--spring),background .2s,color .2s}
.glass .card:active,.glass .mini:active,.glass .hero:active,.glass .stat:active,.glass .wide:active,.glass .face:active,
.glass .chip:active,.glass .btn:active,.glass .seg button:active{transform:scale(.965);transition-duration:.12s}
.glass .ib:active,.glass #tabs button:active{transform:scale(.88);transition-duration:.12s}
.glass .tile:active img{transform:scale(.95)}
.closing .vbar,.closing .hud{opacity:0!important;pointer-events:none}
@media (prefers-reduced-motion:reduce){*{animation:none!important;transition:none!important}}
</style></head>
<body class="__LOOK__">
<div id="boot"><span>VR GALLERY // LINK ESTABLISHED</span></div>
<header id="bar">
  <button class="ib" id="back" hidden aria-label="Back"></button>
  <div class="ttl"><h1 id="title"></h1><span id="subtitle"></span></div>
  <button class="ib" id="bLook" aria-label="This phone" hidden></button>
  <button class="ib" id="bSel" aria-label="Select" hidden></button>
  <button class="ib" id="bCols" aria-label="Grid size" hidden></button>
  <button class="ib" id="bSearch" aria-label="Search"></button>
</header>
<main id="views"></main>
<nav id="tabs"></nav>
<div id="selbar"><button class="ib" id="selX" aria-label="Cancel"></button><b id="selN">0 selected</b>
  <button class="ib edit" id="selFav" aria-label="Favorite"></button><button class="ib edit" id="selAlb" aria-label="Add to album"></button>
  <button class="ib edit" id="selDel" aria-label="Move to Recycle Bin"></button><button class="ib" id="selDl" aria-label="Download"></button></div>
<div id="viewer">
  <div id="vbg"></div>
  <div id="vstage"><img id="vimg" alt=""><video id="vvid" controls playsinline preload="metadata" hidden></video></div>
  <div class="hud"><i></i><i></i></div>
  <div class="vbar top"><button class="ib" id="vClose" aria-label="Close"></button><span id="vcount"></span>
    <button class="ib edit" id="vFav" aria-label="Favorite"></button><button class="ib" id="vPlay" aria-label="Slideshow"></button><button class="ib" id="vInfo" aria-label="Details"></button></div>
  <div class="vbar bottom"><button class="ib vnav" id="vPrev"></button><div class="vmeta"><b id="vw"></b><span id="vt"></span></div>
    <button class="ib vnav" id="vNext"></button><button class="ib" id="vDl" aria-label="Download"></button></div>
</div>
<div id="scrim"></div>
<div id="sheet"><div class="grab"></div><div id="sheetBody"></div></div>
<div id="search"><div class="srow"><button class="ib" id="sBack"></button><input id="sIn" type="search" placeholder="Worlds, people, file names…" autocomplete="off"></div>
  <div id="sOut"></div></div>
<div id="toast"></div>
<script>
"use strict";
// The look: the PC's (Modern or Cyber), or Liquid Glass -- the default on an
// iPhone or iPad, and a choice on any phone (Home > the sliders button).
const PC_LOOK = document.body.classList.contains("cyber") ? "cyber" : "modern";
const IOS = /iPhone|iPad|iPod/.test(navigator.userAgent) || (navigator.platform === "MacIntel" && navigator.maxTouchPoints > 1);
function lookPref() { try { return localStorage.getItem("look") || "auto"; } catch (e) { return "auto"; } }
function lookNow() { const p = lookPref(); return p === "auto" ? (IOS ? "glass" : PC_LOOK) : p === "pc" ? PC_LOOK : p; }
function applyLook() {
  const look = lookNow();
  document.body.classList.remove("cyber", "modern", "glass"); document.body.classList.add(look);
  const m = document.querySelector('meta[name="theme-color"]'); if (m && look === "glass") m.content = "#06070c";
  placePill();
}
const CYBER = lookNow() === "cyber";
const $ = (s, r) => (r || document).querySelector(s);
function el(tag, cls, text) { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; }
const NS = "http://www.w3.org/2000/svg";
const ICONS = {
  home: ["M3 10.5 12 3l9 7.5", "M5 9.5V21h14V9.5", "M9.5 21v-6h5v6"],
  photos: ["M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z", "M10 8.5a1.5 1.5 0 1 1-3 0 1.5 1.5 0 1 1 3 0z", "M21 15l-5-5L5 21"],
  globe: ["M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0z", "M2 12h20", "M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"],
  users: ["M17 21v-2a4 4 0 0 0-4-4H5a4 4 0 0 0-4 4v2", "M13 7a4 4 0 1 1-8 0 4 4 0 1 1 8 0z", "M23 21v-2a4 4 0 0 0-3-3.87", "M16 3.13a4 4 0 0 1 0 7.75"],
  layers: ["M12 2 2 7l10 5 10-5-10-5z", "M2 17l10 5 10-5", "M2 12l10 5 10-5"],
  search: ["M19 11a8 8 0 1 1-16 0 8 8 0 1 1 16 0z", "M21 21l-4.35-4.35"],
  grid: ["M3 3h7v7H3z", "M14 3h7v7h-7z", "M14 14h7v7h-7z", "M3 14h7v7H3z"],
  select: ["M9 11l3 3L22 4", "M21 12v7a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h11"],
  x: ["M18 6 6 18", "M6 6l12 12"],
  back: ["M15 18l-6-6 6-6"],
  next: ["M9 18l6-6-6-6"],
  info: ["M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0z", "M12 16v-4", "M12 8h.01"],
  download: ["M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4", "M7 10l5 5 5-5", "M12 15V3"],
  play: ["M6 4l14 8-14 8V4z"],
  pause: ["M6 4h4v16H6z", "M14 4h4v16h-4z"],
  star: ["M12 2l3.09 6.26L22 9.27l-5 4.87 1.18 6.88L12 17.77l-6.18 3.25L7 14.14 2 9.27l6.91-1.01L12 2z"],
  open: ["M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6", "M15 3h6v6", "M10 14 21 3"],
  shuffle: ["M16 3h5v5", "M4 20 21 3", "M21 16v5h-5", "M15 15l6 6", "M4 4l5 5"],
  film: ["M3 3h18v18H3z", "M7 3v18", "M17 3v18", "M3 12h18", "M3 7.5h4", "M3 16.5h4", "M17 16.5h4", "M17 7.5h4"],
  clock: ["M22 12a10 10 0 1 1-20 0 10 10 0 1 1 20 0z", "M12 6v6l4 2"],
  trash: ["M3 6h18", "M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6", "M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2", "M10 11v6", "M14 11v6"],
  plus: ["M12 5v14", "M5 12h14"],
  sliders: ["M4 21v-7", "M4 10V3", "M12 21v-9", "M12 8V3", "M20 21v-5", "M20 12V3", "M1 14h6", "M9 8h6", "M17 16h6"],
};
function icon(name, size, fill) {
  const s = document.createElementNS(NS, "svg");
  s.setAttribute("viewBox", "0 0 24 24"); s.setAttribute("width", size || 22); s.setAttribute("height", size || 22);
  s.setAttribute("class", "ic" + (fill ? " fill" : ""));
  for (const d of ICONS[name]) { const p = document.createElementNS(NS, "path"); p.setAttribute("d", d); s.append(p); }
  return s;
}
function setIcon(btn, name, size) { btn.textContent = ""; btn.append(icon(name, size)); }

// ---------- words ----------
const MONTHS = ["January","February","March","April","May","June","July","August","September","October","November","December"];
const WD = ["Sunday","Monday","Tuesday","Wednesday","Thursday","Friday","Saturday"];
function dateOf(d) { return new Date(d + "T12:00:00"); }
function dayLabel(d) {
  if (!d) return "Undated";
  const x = dateOf(d), now = new Date(), y = new Date(now); y.setDate(now.getDate() - 1);
  const same = (a, b) => a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  if (same(x, now)) return "Today";
  if (same(x, y)) return "Yesterday";
  return WD[x.getDay()] + ", " + MONTHS[x.getMonth()] + " " + x.getDate() + (x.getFullYear() !== now.getFullYear() ? ", " + x.getFullYear() : "");
}
function monthLabel(k) { return MONTHS[+k.slice(5, 7) - 1] + " " + k.slice(0, 4); }
function timeOf(t) { return t && t.length >= 16 ? t.slice(11, 16) : ""; }
function ago(d) {
  if (!d) return "";
  const days = Math.round((Date.now() - dateOf(d.slice(0, 10))) / 864e5);
  if (days <= 0) return "today"; if (days === 1) return "yesterday";
  if (days < 30) return days + " days ago";
  if (days < 365) { const m = Math.max(1, Math.round(days / 30)); return m === 1 ? "a month ago" : m + " months ago"; }
  const y = Math.round(days / 365); return y <= 1 ? "a year ago" : y + " years ago";
}
function n(x, word) { return x.toLocaleString() + " " + word + (x === 1 ? "" : "s"); }
function bytes(b) { return b >= 1e9 ? (b / 1e9).toFixed(1) + " GB" : b >= 1e6 ? (b / 1e6).toFixed(1) + " MB" : Math.round(b / 1e3) + " KB"; }

// Whether the PC lets this phone change things (Settings > Phone access);
// every control for it is hidden until the answer says yes.
let EDIT = false;
function syncEdit() { document.querySelectorAll(".edit").forEach(e => e.hidden = !EDIT); }
async function post(what, data) {
  let r;
  try {
    r = await fetch("/api/act", {method: "POST", credentials: "same-origin",
      headers: {"Content-Type": "application/json", "X-VRG": "1"}, body: JSON.stringify(Object.assign({do: what}, data))});
  } catch (e) { toast("Can't reach VR Gallery. Is it running on your PC?"); throw e; }
  let out = {};
  try { out = await r.json(); } catch (e) {}
  if (!r.ok || !out.ok) { toast(out.error || "That did not work."); if (r.status === 403 && /off/.test(out.error || "")) { EDIT = false; syncEdit(); } throw new Error("refused"); }
  for (const v of Object.values(tabViews)) v.born = 0;     // the tabs are stale now: rebuilt when next opened at the top
  return out;
}
let toastT = 0;
function toast(msg) { const t = $("#toast"); t.textContent = msg; t.classList.add("on"); clearTimeout(toastT); toastT = setTimeout(() => t.classList.remove("on"), 2600); }
async function api(path) {
  let r;
  try { r = await fetch(path, {credentials: "same-origin"}); }
  catch (e) { toast("Can't reach VR Gallery. Is it running on your PC?"); throw e; }
  if (r.status === 403 || r.status === 429) { location.reload(); throw new Error("locked"); }
  if (!r.ok) throw new Error("HTTP " + r.status);
  return r.json();
}
function img(src, cls) { const i = el("img", cls); i.alt = ""; i.loading = "lazy"; i.decoding = "async"; if (src) i.src = src; return i; }
const cache = {};
async function cached(path) { return cache[path] || (cache[path] = api(path).catch(e => { delete cache[path]; throw e; })); }

// ---------- views: a stack, each keeping its own DOM and scroll ----------
const stack = [];
let pushed = 0, ignorePop = 0, onPop = null;
// Closing an overlay from a button takes its history entry off too; that back
// must not ALSO pop a view, so it is marked to be ignored -- and anything that
// should happen after it (opening a world from the details sheet) waits for it.
function backThen(steps, fn) { onPop = fn || null; ignorePop++; history.go(-steps); }
function cur() { return stack[stack.length - 1]; }
function slideIn(e, cls) {
  // a page pushed comes in from the right, the one you go back to from the
  // left -- iOS's navigation stack (the glass look's CSS gives the motion)
  e.classList.remove("in-push", "in-pop"); void e.offsetWidth; e.classList.add(cls);
  e.addEventListener("animationend", () => e.classList.remove(cls), {once: true});
}
function mount(v, pushedIn) {
  const c = cur(); if (c) { c.scroll = window.scrollY; c.el.hidden = true; }
  stack.push(v); $("#views").append(v.el); syncBar(); window.scrollTo(0, 0);
  if (pushedIn) slideIn(v.el, "in-push");
}
function push(v) { endSelect(); mount(v, true); pushed++; history.pushState({d: pushed}, ""); }
function pop() {
  if (stack.length < 2) return;
  const v = stack.pop(); v.el.remove(); pushed = Math.max(0, pushed - 1);
  const c = cur(); c.el.hidden = false; syncBar(); window.scrollTo(0, c.scroll || 0);
  slideIn(c.el, "in-pop");
}
function syncBar() {
  const v = cur(); if (!v) return;          // a view still being built, not mounted yet
  $("#title").textContent = v.title; $("#subtitle").textContent = v.sub || "";
  $("#back").hidden = stack.length < 2;
  $("#bSel").hidden = $("#bCols").hidden = !v.list;
  $("#bLook").hidden = !v.home;
}
const TABS = [["home", "Home", "home"], ["photos", "Photos", "photos"], ["worlds", "Worlds", "globe"], ["people", "People", "users"], ["albums", "Albums", "layers"]];
let tab = "";
const tabViews = {};
function setTab(name) {
  endSelect();
  if (pushed) { backThen(pushed); pushed = 0; }
  while (stack.length > 1) stack.pop().el.remove();
  const was = stack.pop();
  if (was) { was.scroll = window.scrollY; was.el.hidden = true; }
  tab = name;
  for (const b of $("#tabs").querySelectorAll("button")) b.classList.toggle("on", b.dataset.tab === name);
  placePill();
  // A tab keeps its page -- and where you had scrolled to -- for when you come
  // back; it is built again only when it has gone stale at the top of itself.
  let v = tabViews[name];
  if (v && Date.now() - v.born > 300000 && (v.scroll || 0) < 80) { v.el.remove(); v = null; }
  if (!v) { v = tabViews[name] = VIEWS[name](); v.born = Date.now(); v.scroll = 0; $("#views").append(v.el); }
  else v.el.hidden = false;
  stack.push(v); syncBar(); window.scrollTo(0, v.scroll || 0);
}
window.addEventListener("popstate", () => {
  if (ignorePop) { ignorePop--; if (!ignorePop && onPop) { const f = onPop; onPop = null; f(); } return; }
  if ($("#sheet").classList.contains("open")) return closeSheet(true);
  if (V.open) return closeViewer(true);
  if ($("#search").classList.contains("open")) return closeSearch(true);
  if (selecting) { endSelect(); return; }
  pop();
});
function view(title, sub) { const v = {title, sub, el: el("section", "view")}; return v; }

// ---------- a list of photos (all, favorites, a world, a person, a month...) ----------
function photoList(v, query, opts) {
  opts = opts || {};
  const L = {query, items: [], total: 0, loading: false, done: false, lastDay: null, grid: null, dayN: null, dayCount: 0, v};
  v.list = L;
  const body = el("div"); v.el.append(body);
  delegate(body, L);
  async function more() {
    if (L.loading || L.done) return;
    L.loading = true;
    try {
      const page = await api("/api/photos?" + query + "&offset=" + L.items.length + "&limit=120");
      L.total = page.total;
      if (opts.onTotal) opts.onTotal(page.total);
      for (const it of page.items) add(it);
      if (L.items.length >= L.total) {
        L.done = true;
        if (!L.total) body.append(empty(opts.empty || "Nothing here yet", opts.emptySub || ""));
      } else sentinel();
    } finally { L.loading = false; }
  }
  function add(it) {
    if (it.d !== L.lastDay || !L.grid) {
      L.lastDay = it.d; L.dayCount = 0;
      L.group = el("section", "dg");
      const h = el("div", "day"); const b = el("b", null, dayLabel(it.d)); L.dayN = el("span");
      h.append(b, el("i"), L.dayN);
      L.grid = el("div", "grid"); L.group.append(h, L.grid); body.append(L.group);
    }
    L.dayCount++; L.dayN.textContent = String(L.dayCount);
    // what the day will measure, so the page is the right length before it is drawn
    const side = (innerWidth - 20) / cols;
    L.group.style.containIntrinsicSize = "auto " + Math.round(44 + Math.ceil(L.dayCount / cols) * (side + 3)) + "px";
    const i = L.items.length; L.items.push(it);
    L.grid.append(tile(i, it));
  }
  function sentinel() {
    const s = el("div", "sentinel"); body.append(s);
    const io = new IntersectionObserver(es => { if (es.some(e => e.isIntersecting)) { io.disconnect(); s.remove(); more(); } }, {rootMargin: "1200px"});
    io.observe(s);
  }
  L.more = more;
  more();
  return L;
}
function tile(i, it) {
  const b = el("button", "tile"); b.dataset.id = it.id; b.dataset.i = i;
  if (it.v) { b.classList.add("video"); b.append(icon("film", 26)); }
  else { const im = img("/t/" + it.id); im.onload = () => b.classList.add("ok"); b.append(im); }
  if (it.f) b.append(starBadge());
  b.append(el("span", "chk"));
  return b;
}
function markFav(id, on) {
  for (const L of lists()) for (const it of L.items) if (it.id === id) it.f = on;
  document.querySelectorAll('.tile[data-id="' + id + '"]').forEach(t => {
    const s = t.querySelector(".star"); if (on && !s) t.insertBefore(starBadge(), t.querySelector(".chk")); if (!on && s) s.remove(); });
}
function markGone(ids) {
  const set = new Set(ids);
  for (const L of lists()) for (const it of L.items) if (set.has(it.id) && !it.gone) { it.gone = true; L.total = Math.max(0, L.total - 1); }
  for (const id of ids) document.querySelectorAll('.tile[data-id="' + id + '"]').forEach(t => t.classList.add("gone"));
}
function lists() { const out = []; for (const v of stack.concat(Object.values(tabViews))) if (v.list && !out.includes(v.list)) out.push(v.list); return out; }
function starBadge() { const s = icon("star", 14, true); s.classList.add("star"); return s; }
function delegate(body, L) {
  // One listener per list, not six per photo: a long list held thousands of
  // closures, and building each tile cost more than drawing it.
  let t = 0, moved = false, x0 = 0, y0 = 0, long = false;
  const tileAt = e => e.target.closest && e.target.closest(".tile");
  body.addEventListener("pointerdown", e => {
    const b = tileAt(e); if (!b) return;
    long = false; moved = false; x0 = e.clientX; y0 = e.clientY;
    t = setTimeout(() => { long = true; if (navigator.vibrate) navigator.vibrate(12); startSelect(); toggleSel(b, +b.dataset.id); }, 480);
  });
  body.addEventListener("pointermove", e => { if (t && Math.abs(e.clientX - x0) + Math.abs(e.clientY - y0) > 10) { moved = true; clearTimeout(t); t = 0; } }, {passive: true});
  for (const ev of ["pointerup", "pointercancel"]) body.addEventListener(ev, () => { clearTimeout(t); t = 0; });
  body.addEventListener("contextmenu", e => { if (tileAt(e)) e.preventDefault(); });
  body.addEventListener("click", e => {
    const b = tileAt(e); if (!b || long || moved) return;
    if (selecting) toggleSel(b, +b.dataset.id); else openViewer(L, +b.dataset.i, b);
  });
}
function empty(title, sub) { const e = el("div", "empty"); e.append(el("b", null, title)); if (sub) e.append(el("span", null, sub)); return e; }

// ---------- grid size and selection ----------
let cols = 0;
try { cols = +(localStorage.getItem("cols") || 0); } catch (e) {}
cols = cols || (innerWidth >= 600 ? 5 : 3);
function applyCols() { document.body.style.setProperty("--cols", cols); }
applyCols();
let selecting = false; const picked = new Set();
function startSelect() { if (selecting) return; selecting = true; picked.clear(); document.body.classList.add("selecting"); syncSel(); }
function endSelect() {
  if (!selecting) return; selecting = false; document.body.classList.remove("selecting");
  document.querySelectorAll(".tile.sel").forEach(t => t.classList.remove("sel")); picked.clear();
}
function toggleSel(b, id) { if (picked.has(id)) { picked.delete(id); b.classList.remove("sel"); } else { picked.add(id); b.classList.add("sel"); } syncSel(); }
function syncSel() { $("#selN").textContent = picked.size ? String(picked.size) : "Tap photos"; }
function zipSheet() {
  if (!picked.size) return toast("Tap the photos first.");
  const body = $("#sheetBody"); body.textContent = "";
  body.append(el("h3", null, "Download " + n(picked.size, "photo")), el("div", "when", "As one ZIP file"));
  const acts = el("div", "acts");
  const a = el("button", "btn"); a.append(icon("download", 18), el("span", null, "Phone size"));
  const b = el("button", "btn ghost"); b.append(icon("download", 18), el("span", null, "Originals"));
  a.onclick = () => { closeSheet(); zip("phone"); }; b.onclick = () => { closeSheet(); zip("orig"); };
  acts.append(a, b); body.append(acts); raiseSheet();
}
function zip(size) {
  if (!picked.size) return toast("Tap the photos to send first.");
  if (picked.size > 200) return toast("At most 200 at a time.");
  const a = el("a"); a.href = "/z?size=" + size + "&ids=" + [...picked].join(","); a.download = "VRChat photos.zip";
  document.body.append(a); a.click(); a.remove();
  toast(size === "orig" ? "Packing the originals…" : "Packing phone-size copies…"); endSelect();
}

// ---------- the tabs ----------
const VIEWS = {
  home() {
    const v = view("__NAME__", ""); v.home = true;
    const box = v.el;
    const sk = el("div", "hero skel"); box.append(sk);
    api("/api/home").then(h => {
      sk.remove();
      v.sub = n(h.photos, "photo") + " · " + bytes(h.bytes); syncBar();
      if (h.latest) {
        const hero = el("button", "hero"); hero.append(img("/v/" + h.latest.id));
        const cap = el("div", "cap"); cap.append(el("small", null, "Latest · " + ago(h.latest.t)), el("b", null, h.latest.w || "Unknown world"),
          el("span", null, dayLabel(h.latest.t.slice(0, 10)) + (timeOf(h.latest.t) ? " · " + timeOf(h.latest.t) : "")));
        hero.append(cap);
        hero.onclick = () => openList("All photos", "f=all", null, true);
        box.append(hero);
      }
      const st = el("div", "stats");
      for (const [num, lab] of [[h.photos.toLocaleString(), "photos"], [h.days.toLocaleString(), "days"], [h.worlds.toLocaleString(), "worlds"], [h.favorites.toLocaleString(), "favorites"]]) {
        const s = el("div", "stat"); s.append(el("b", null, num), el("span", null, lab)); st.append(s);
      }
      st.lastChild.onclick = () => openList("Favorites", "f=fav");
      box.append(st);
      if (h.on_this_day.length) {
        box.append(section("On this day"));
        const strip = el("div", "strip");
        for (const m of h.on_this_day) strip.append(mini(m.cover, m.years === 1 ? "1 year ago" : m.years + " years ago",
          dayLabel(m.day), n(m.n, "photo"), () => openList(dayLabel(m.day), "day=" + m.day)));
        box.append(strip);
      }
      if (h.recent.length) {
        box.append(section("Where you've been", "All", () => setTab("worlds")));
        const strip = el("div", "strip");
        for (const w of h.recent) strip.append(mini(w.cover, null, w.name, n(w.n, "photo") + " · " + ago(w.last), () => openWorld(w)));
        box.append(strip);
      }
      if (h.people.length) {
        box.append(section("People you were with", "All", () => setTab("people")));
        const f = el("div", "faces");
        for (const p of h.people) { const b = el("button", "face"); const im = el("div", "im"); if (p.cover) im.append(img("/t/" + p.cover)); b.append(im, el("b", null, p.name)); b.onclick = () => openPerson(p); f.append(b); }
        box.append(f);
      }
      if (h.random_day) {
        const r = el("button", "wide"); r.append(icon("shuffle", 18), el("span", null, "Take me to a random day"));
        r.onclick = async () => { const hh = await api("/api/home"); const d = hh.random_day || h.random_day; openList(dayLabel(d), "day=" + d); };
        box.append(r);
      }
      if (!h.photos) box.append(empty("No photos yet", "Take some in VRChat, and they show up here."));
    }).catch(() => { sk.remove(); box.append(empty("Couldn't load", "Pull down to try again.")); });
    return v;
  },
  photos() {
    const v = view("Photos", "");
    const seg = el("div", "seg"); v.el.append(seg);
    const holder = el("div"); v.el.append(holder);
    const modes = [["all", "All"], ["fav", "Favorites"], ["months", "Months"]];
    function pick(mode) {
      for (const b of seg.children) b.classList.toggle("on", b.dataset.m === mode);
      holder.textContent = ""; v.list = null;
      if (mode === "months") { months(holder); syncBar(); return; }
      const inner = {el: holder, title: v.title};
      photoList(inner, "f=" + mode, {onTotal: t => { v.sub = n(t, "photo"); syncBar(); },
        empty: mode === "fav" ? "No favorites yet" : "No photos yet", emptySub: mode === "fav" ? "Star photos in VR Gallery on your PC." : ""});
      v.list = inner.list; syncBar();
    }
    for (const [m, lab] of modes) { const b = el("button", null, lab); b.dataset.m = m; b.onclick = () => { window.scrollTo(0, 0); pick(m); }; seg.append(b); }
    pick("all");
    return v;
  },
  worlds() {
    const v = view("Worlds", "");
    cards(v, "/api/worlds", w => [w.cover, w.name, n(w.n, "photo") + " · " + ago(w.last)], openWorld, "Filter worlds…", "No worlds yet");
    return v;
  },
  people() {
    const v = view("People", "who was in the instance with you");
    cards(v, "/api/people", p => [p.cover, p.name, n(p.n, "photo") + " · " + ago(p.last)], openPerson, "Filter people…", "Nobody yet", true);
    return v;
  },
  albums() {
    const v = view("Albums", "");
    cards(v, "/api/albums", a => [a.cover, a.name, n(a.n, "photo")], a => openList(a.name, "album=" + a.id, a.cover), "Filter albums…", "No albums yet");
    return v;
  },
};
function section(title, more, onMore) {
  const s = el("div", "sec"); s.append(el("h2", null, title));
  if (more) { const b = el("button", "more", more); b.onclick = onMore; s.append(b); }
  return s;
}
function mini(cover, badge, title, sub, onclick) {
  const b = el("button", "mini"); const im = el("div", "im");
  if (cover) im.append(img("/t/" + cover)); if (badge) im.append(el("span", "badge", badge));
  b.append(im, el("b", null, title), el("span", null, sub)); b.onclick = onclick; return b;
}
function cards(v, path, fields, onclick, ph, emptyText, round) {
  const f = el("input", "filter"); f.type = "search"; f.placeholder = ph;
  const box = el("div", "cards" + (round ? " round" : "")); v.el.append(f, box);
  cached(path).then(list => {
    v.sub = v.sub || n(list.length, "item"); syncBar();
    const made = list.map(x => { const [cover, title, sub] = fields(x); const c = el("button", "card"); const im = el("div", "im");
      if (cover) im.append(img("/t/" + cover)); const t = el("div", "t"); t.append(el("b", null, title), el("span", null, sub)); c.append(im, t);
      c.onclick = () => onclick(x); c._key = String(title).toLowerCase(); box.append(c); return c; });
    if (!list.length) box.replaceWith(empty(emptyText, ""));
    f.oninput = () => { const q = f.value.trim().toLowerCase(); for (const c of made) c.hidden = !!q && !c._key.includes(q); };
  }).catch(() => box.append(empty("Couldn't load", "")));
}
function months(holder) {
  cached("/api/months").then(list => {
    let year = "", grid = null;
    for (const m of list) {
      const y = m.k.slice(0, 4);
      if (y !== year) { year = y; holder.append(el("div", "yr", y)); grid = el("div", "cards"); holder.append(grid); }
      const c = el("button", "card"); const im = el("div", "im"); if (m.cover) im.append(img("/t/" + m.cover));
      const t = el("div", "t"); t.append(el("b", null, MONTHS[+m.k.slice(5, 7) - 1]), el("span", null, n(m.n, "photo")));
      c.append(im, t); c.onclick = () => openList(monthLabel(m.k), "month=" + m.k, m.cover); grid.append(c);
    }
    if (!list.length) holder.append(empty("No photos yet", ""));
  });
}
function openWorld(w) { openList(w.name, "world=" + encodeURIComponent(w.id), w.cover); }
function openPerson(p) { openList(p.name, "person=" + encodeURIComponent(p.name), p.cover); }
function openList(title, query, cover, noBanner) {
  const v = view(title, "");
  if (cover && !noBanner) {
    const bn = el("div", "banner"); bn.append(img("/t/" + cover));
    const d = el("div"); const tb = el("b", null, title), ts = el("span", null, ""); d.append(tb, ts); bn.append(d); v.el.append(bn);
    v._bsub = ts;
  }
  push(v);
  photoList(v, query, {onTotal: t => { v.sub = n(t, "photo"); if (v._bsub) v._bsub.textContent = v.sub; syncBar(); }});
}

// ---------- the viewer ----------
const V = {open: false, L: null, i: 0, s: 1, tx: 0, ty: 0, show: null, pts: new Map(), g: null, lastTap: 0, tapT: 0, play: 0};
const vimg = $("#vimg"), vvid = $("#vvid"), vstage = $("#vstage"), viewer = $("#viewer");
const SPRING_OK = window.CSS && CSS.supports && CSS.supports("transition-timing-function", "linear(0, 1)");
function ease() {
  return document.body.classList.contains("glass")
    ? ".5s " + (SPRING_OK ? "var(--spring)" : "cubic-bezier(.2,.9,.25,1.08)") : ".22s cubic-bezier(.2,.8,.2,1)";
}
let closeT = 0;
function openViewer(L, i, fromTile) {
  clearTimeout(closeT); viewer.classList.remove("closing"); $("#vbg").style.opacity = "";
  V.L = L; V.open = true; viewer.classList.add("open"); viewer.classList.remove("bare");
  history.pushState({viewer: 1}, "");
  show(i, fromTile);
}
function closeViewer(fromPop) {
  if (!V.open) return;
  stopPlay(); V.open = false; vvid.pause(); vvid.removeAttribute("src"); vvid.hidden = true;
  const it = V.L.items[V.i], t = tileOf(it);
  if (t) t.scrollIntoView({block: "nearest"});
  const done = () => {
    viewer.classList.remove("open", "closing"); vimg.style.transform = ""; vimg.style.transition = "";
    vimg.removeAttribute("src"); $("#vbg").style.opacity = "";
  };
  if (t && it && !it.v && vimg.getAttribute("src")) {
    // back into the tile it came from, the way Photos does it
    const r = t.getBoundingClientRect(), f = fitted();
    viewer.classList.add("closing");
    V.tx = r.left + r.width / 2 - f.W / 2; V.ty = r.top + r.height / 2 - f.H / 2; V.s = Math.max(r.width / f.w, r.height / f.h);
    apply(true); $("#vbg").style.opacity = "0";
    closeT = setTimeout(done, 380);
  } else done();
  if (!fromPop) backThen(1);
}
function tileOf(it) { return it ? cur().el.querySelector('.tile[data-id="' + it.id + '"]') : null; }
function fitted() {
  const it = V.L.items[V.i], W = vstage.clientWidth, H = vstage.clientHeight;
  const r = it.r || (vimg.naturalWidth && vimg.naturalHeight ? vimg.naturalWidth / vimg.naturalHeight : 16 / 9);
  const w = Math.min(W, H * r); return {w, h: w / r, W, H};
}
let rafId = 0;
function apply(anim) {
  if (rafId) { cancelAnimationFrame(rafId); rafId = 0; }
  vimg.style.transition = anim ? "transform " + ease() : "none";
  vimg.style.transform = "translate3d(" + V.tx + "px," + V.ty + "px,0) scale(" + V.s + ")";
  viewer.classList.toggle("zoomed", V.s > 1.01);
}
function frame() {
  // pointer events come faster than the screen draws (120 Hz touch on a 60 Hz
  // page): write the transform once per frame, not once per event
  if (!rafId) rafId = requestAnimationFrame(() => { rafId = 0; apply(false); });
}
function show(i, fromTile, dir) {
  const it = V.L.items[i]; if (!it) return;
  V.i = i; V.s = 1; V.tx = 0; V.ty = 0;
  viewer.classList.toggle("vid", !!it.v);
  $("#vw").textContent = it.w || "Unknown world";
  $("#vt").textContent = dayLabel(it.d) + (timeOf(it.t) ? " · " + timeOf(it.t) : "");
  $("#vcount").textContent = (i + 1) + " / " + V.L.total;
  syncFav();
  if (it.v) {
    vimg.hidden = true; vvid.hidden = false; vvid.src = "/o/" + it.id;
  } else {
    vvid.pause(); vvid.hidden = true; vvid.removeAttribute("src"); vimg.hidden = false;
    vimg.src = "/t/" + it.id;                                   // the thumbnail at once...
    const full = new Image(); full.onload = () => { if (V.i === i && V.open) vimg.src = full.src; }; full.src = "/v/" + it.id;  // ...then sharp
    for (const d of [1, -1, 2]) { const nx = V.L.items[i + d]; if (nx && !nx.v) new Image().src = "/v/" + nx.id; }
    if (fromTile && fromTile.getBoundingClientRect) {
      const r = fromTile.getBoundingClientRect(), f = fitted();
      V.tx = r.left + r.width / 2 - f.W / 2; V.ty = r.top + r.height / 2 - f.H / 2; V.s = Math.max(r.width / f.w, r.height / f.h);
      apply(false); vimg.getBoundingClientRect(); V.tx = V.ty = 0; V.s = 1; apply(true);
    } else if (dir) {
      V.tx = dir * 60; apply(false); vimg.style.opacity = "0"; vimg.getBoundingClientRect();
      V.tx = 0; apply(true); vimg.style.transition += ",opacity .2s"; vimg.style.opacity = "1";
    } else apply(false);
  }
  if (i >= V.L.items.length - 8) V.L.more();
}
function step(d) {
  let nI = V.i + d;
  while (nI >= 0 && nI < V.L.items.length && V.L.items[nI].gone) nI += d;
  if (nI < 0 || nI >= V.L.items.length) { V.tx = 0; apply(true); return false; }
  show(nI, null, d); return true;
}
function syncFav() { const it = V.L && V.L.items[V.i]; const b = $("#vFav"); b.classList.toggle("on", !!(it && it.f)); setIcon(b, "star"); if (it && it.f) b.firstChild.classList.add("fill"); }
async function toggleFav(it) {
  const on = !it.f; markFav(it.id, on); syncFav();
  try { await post("fav", {ids: [it.id], on}); toast(on ? "Added to favorites" : "Removed from favorites"); }
  catch (e) { markFav(it.id, !on); syncFav(); }
}
function clampPan() {
  const f = fitted(), mx = Math.max(0, (f.w * V.s - f.W) / 2), my = Math.max(0, (f.h * V.s - f.H) / 2);
  V.tx = Math.max(-mx, Math.min(mx, V.tx)); V.ty = Math.max(-my, Math.min(my, V.ty));
}
function dist() { const p = [...V.pts.values()]; return Math.hypot(p[0].x - p[1].x, p[0].y - p[1].y); }
function mid() { const p = [...V.pts.values()], b = vstage.getBoundingClientRect(); return {x: (p[0].x + p[1].x) / 2 - b.width / 2, y: (p[0].y + p[1].y) / 2 - b.height / 2}; }
vstage.addEventListener("pointerdown", e => {
  if (V.L.items[V.i] && V.L.items[V.i].v) return;
  vstage.setPointerCapture(e.pointerId); V.pts.set(e.pointerId, {x: e.clientX, y: e.clientY});
  stopPlay();
  if (V.pts.size === 1) V.g = {mode: null, x: e.clientX, y: e.clientY, tx: V.tx, ty: V.ty, t: Date.now()};
  else if (V.pts.size === 2) { const c = mid(); V.g = {mode: "pinch", d: dist(), s: V.s, cx: c.x, cy: c.y, tx: V.tx, ty: V.ty}; }
});
vstage.addEventListener("pointermove", e => {
  if (!V.pts.has(e.pointerId) || !V.g) return;
  V.pts.set(e.pointerId, {x: e.clientX, y: e.clientY});
  const g = V.g;
  if (g.mode === "pinch" && V.pts.size === 2) {
    const c = mid(), s = Math.max(1, Math.min(5, g.s * dist() / g.d));
    V.tx = c.x - (g.cx - g.tx) * s / g.s; V.ty = c.y - (g.cy - g.ty) * s / g.s; V.s = s; frame(); return;
  }
  if (V.pts.size !== 1) return;
  const dx = e.clientX - g.x, dy = e.clientY - g.y;
  if (V.s > 1.01) { V.tx = g.tx + dx; V.ty = g.ty + dy; clampPan(); frame(); g.mode = "pan"; return; }
  if (!g.mode && Math.abs(dx) + Math.abs(dy) > 10) g.mode = Math.abs(dx) > Math.abs(dy) ? "swipe" : (dy > 0 ? "down" : "up");
  if (g.mode === "swipe") { V.tx = dx; frame(); }
  else if (g.mode === "down") { V.ty = dy; V.s = Math.max(.7, 1 - dy / 1600); frame(); $("#vbg").style.opacity = String(Math.max(.25, 1 - dy / 500)); }
});
function endPtr(e) {
  if (!V.pts.has(e.pointerId)) return;
  V.pts.delete(e.pointerId);
  const g = V.g; if (!g) return;
  if (g.mode === "pinch") { if (V.pts.size === 0) { if (V.s < 1.05) { V.s = 1; V.tx = V.ty = 0; } clampPan(); apply(true); V.g = null; } return; }
  if (V.pts.size) return;
  const dx = e.clientX - g.x, dy = e.clientY - g.y; V.g = null;
  if (g.mode === "swipe") { if (Math.abs(dx) > vstage.clientWidth * .18) { if (!step(dx < 0 ? 1 : -1)) toast(dx < 0 ? "That's the last one." : "That's the first one."); } else { V.tx = 0; apply(true); } return; }
  if (g.mode === "down") { if (dy > 110) closeViewer(); else { $("#vbg").style.opacity = ""; V.ty = 0; V.s = 1; apply(true); } return; }
  if (g.mode === "up") { if (dy < -50) openSheet(); return; }
  if (g.mode === "pan") return;
  if (Date.now() - g.t < 300) {                                  // a tap: one toggles the bars, two zoom
    const now = Date.now();
    if (now - V.lastTap < 300) {
      clearTimeout(V.tapT); V.lastTap = 0;
      if (V.s > 1.01) { V.s = 1; V.tx = V.ty = 0; }
      else { const b = vstage.getBoundingClientRect(), px = e.clientX - b.width / 2, py = e.clientY - b.height / 2; V.s = 2.6; V.tx = -px * 1.6; V.ty = -py * 1.6; clampPan(); }
      apply(true);
    } else { V.lastTap = now; V.tapT = setTimeout(() => viewer.classList.toggle("bare"), 300); }
  }
}
vstage.addEventListener("pointerup", endPtr);
vstage.addEventListener("pointercancel", endPtr);
document.addEventListener("keydown", e => {
  if (!V.open) return;
  if (e.key === "ArrowRight") step(1); else if (e.key === "ArrowLeft") step(-1);
  else if (e.key === "Escape") { if ($("#sheet").classList.contains("open")) history.back(); else closeViewer(); }
});
function stopPlay() { if (V.play) { clearInterval(V.play); V.play = 0; setIcon($("#vPlay"), "play"); } }
$("#vPlay").onclick = () => {
  if (V.play) return stopPlay();
  setIcon($("#vPlay"), "pause"); viewer.classList.add("bare"); toast("Slideshow: tap to stop");
  V.play = setInterval(() => { if (!step(1)) stopPlay(); }, 4000);
};
$("#vClose").onclick = () => closeViewer();
$("#vPrev").onclick = () => step(-1);
$("#vNext").onclick = () => step(1);
$("#vInfo").onclick = () => openSheet();
$("#vDl").onclick = () => openSheet(true);

// ---------- the details sheet ----------
async function openSheet(focusDownload) {
  const it = V.L.items[V.i]; if (!it) return;
  const body = $("#sheetBody"); body.textContent = "";
  body.append(el("h3", null, it.w || "Unknown world"), el("div", "when", dayLabel(it.d) + (timeOf(it.t) ? " · " + timeOf(it.t) : "")));
  const acts = el("div", "acts");
  const a1 = el("a", "btn"); a1.append(icon("download", 18), el("span", null, "Phone size")); a1.href = "/v/" + it.id + "?dl=1";
  const a2 = el("a", "btn ghost"); a2.append(icon("download", 18), el("span", null, "Original")); a2.href = "/o/" + it.id + "?dl=1";
  if (it.v) { a1.href = a2.href; a1.lastChild.textContent = "Download"; a2.href = "/o/" + it.id; a2.lastChild.textContent = "Open"; a2.firstChild.replaceWith(icon("open", 18)); }
  acts.append(a1, a2);
  body.append(acts);
  if (EDIT) {
    const ed = el("div", "acts");
    const bAlb = el("button", "btn ghost"); bAlb.append(icon("layers", 18), el("span", null, "Add to album"));
    bAlb.onclick = () => albumPicker([it.id]);
    const bDel = el("button", "btn danger"); bDel.append(icon("trash", 18), el("span", null, "Recycle Bin"));
    bDel.onclick = () => recycle([it.id], true);
    ed.append(bAlb, bDel); body.append(ed);
  }
  const kv = el("dl", "kv"); body.append(kv);
  raiseSheet();
  try {
    const d = await api("/api/photo/" + it.id);
    const row = (k, val) => { kv.append(el("dt", null, k)); const dd = el("dd"); if (typeof val === "string") dd.textContent = val; else dd.append(val); kv.append(dd); };
    if (d.world_id) { const c = el("button", "chip on", d.w || "Unknown world"); c.onclick = () => leaveViewer(() => openWorld({id: d.world_id, name: d.w, cover: d.id})); row("World", c); }
    if (d.people.length) { const ch = el("div", "chips"); for (const p of d.people) { const c = el("button", "chip", p); c.onclick = () => leaveViewer(() => openPerson({name: p, cover: d.id})); ch.append(c); } row("With", ch); }
    if (d.avatar) row("Avatar", d.avatar);
    if (d.instance) row("Instance", d.instance);
    if (EDIT) {
      const rt = el("div", "rate");
      const paint = n => [...rt.children].forEach((b, k) => b.classList.toggle("on", k < n));
      let cur = d.rating || 0;
      for (let k = 1; k <= 5; k++) {
        const b = el("button"); b.append(icon("star", 26, true)); b.setAttribute("aria-label", k + " stars");
        b.onclick = async () => { const nv = cur === k ? 0 : k; paint(nv);
          try { await post("rate", {ids: [it.id], stars: nv}); cur = nv; toast(nv ? "Rated " + "★".repeat(nv) : "Rating cleared"); } catch (e) { paint(cur); } };
        rt.append(b);
      }
      paint(cur); row("Rating", rt);
    } else if (d.rating) row("Rating", "★".repeat(d.rating));
    if (d.wh[0]) row("Size", d.wh[0] + " × " + d.wh[1] + " · " + bytes(d.size)); else row("Size", bytes(d.size));
    row("File", d.file);
  } catch (e) { /* the buttons still work */ }
}
function raiseSheet() { $("#sheet").scrollTop = 0; $("#sheet").classList.add("open"); $("#scrim").classList.add("open"); history.pushState({sheet: 1}, ""); }
function lookSheet() {
  const body = $("#sheetBody"); body.textContent = "";
  body.append(el("h3", null, "This phone"), el("div", "when", "Only this phone remembers these."));
  const pcName = PC_LOOK === "cyber" ? "Cyber, like the PC" : "Modern, like the PC";
  function group(title, opts, now, set) {
    body.append(el("div", "opt-h", title));
    const box = el("div", "opts");
    for (const [val, label] of opts) {
      const c = el("button", "chip" + (val === now ? " on" : ""), label);
      c.onclick = () => { set(val); for (const x of box.children) x.classList.toggle("on", x === c); };
      box.append(c);
    }
    body.append(box);
  }
  group("Look", [["auto", IOS ? "Automatic (Liquid Glass)" : "Automatic (" + pcName + ")"], ["glass", "Liquid Glass"], ["pc", pcName]], lookPref(),
        v => { try { localStorage.setItem("look", v); } catch (e) {} applyLook(); });
  group("Photos per row", [[2, "2"], [3, "3"], [4, "4"], [5, "5"]], cols,
        v => { cols = v; try { localStorage.setItem("cols", v); } catch (e) {} applyCols(); });
  raiseSheet();
}
async function albumPicker(ids) {
  const body = $("#sheetBody"); body.textContent = "";
  body.append(el("h3", null, "Add to album"), el("div", "when", ids.length === 1 ? "1 photo" : ids.length + " photos"));
  const box = el("div", "alist"); body.append(box);
  const nb = el("button"); nb.append(icon("plus", 18), el("b", null, "New album…"));
  nb.onclick = async () => {
    const name = (prompt("Name of the new album") || "").trim(); if (!name) return;
    try { await post("album_new", {ids, name}); delete cache["/api/albums"]; toast("Added to " + name); closeSheet(); endSelect(); } catch (e) {}
  };
  box.append(nb);
  if (!$("#sheet").classList.contains("open")) raiseSheet();
  let list = [];
  try { delete cache["/api/albums"]; list = await cached("/api/albums"); } catch (e) {}
  for (const a of list) {
    const b = el("button"); b.append(icon("layers", 18), el("b", null, a.name), el("span", null, String(a.n)));
    b.onclick = async () => { try { await post("album_add", {ids, album: a.id}); delete cache["/api/albums"]; toast("Added to " + a.name); closeSheet(); endSelect(); } catch (e) {} };
    box.append(b);
  }
}
async function recycle(ids, fromViewer) {
  const what = ids.length === 1 ? "this photo" : ids.length + " photos";
  if (!confirm("Move " + what + " to the Recycle Bin on your PC? You can restore it from there.")) return;
  let out;
  try { out = await post("recycle", {ids}); } catch (e) { return; }
  const gone = out.removed || [];
  markGone(gone);
  toast(gone.length === 1 ? "Moved to the Recycle Bin" : gone.length + " moved to the Recycle Bin");
  if (fromViewer && V.open) {
    if ($("#sheet").classList.contains("open")) closeSheet();
    if (!step(1) && !step(-1)) closeViewer();
  }
}
function closeSheet(fromPop) { $("#sheet").classList.remove("open"); $("#scrim").classList.remove("open"); if (!fromPop) backThen(1); }
function leaveViewer(then) {
  // the sheet and the viewer each hold a history entry; take both off, then go on
  $("#sheet").classList.remove("open"); $("#scrim").classList.remove("open");
  stopPlay(); V.open = false; vvid.pause(); vvid.removeAttribute("src"); viewer.classList.remove("open"); vimg.removeAttribute("src");
  backThen(2, then);
}
$("#scrim").onclick = () => closeSheet();
let sy0 = null;
$("#sheet").addEventListener("touchstart", e => { sy0 = $("#sheet").scrollTop <= 0 ? e.touches[0].clientY : null; }, {passive: true});
$("#sheet").addEventListener("touchend", e => { if (sy0 != null && e.changedTouches[0].clientY - sy0 > 80) closeSheet(); sy0 = null; }, {passive: true});

// ---------- search ----------
let sT = 0;
function openSearch() { $("#search").classList.add("open"); history.pushState({search: 1}, ""); setTimeout(() => $("#sIn").focus(), 50); }
function closeSearch(fromPop) { $("#search").classList.remove("open"); $("#sIn").blur(); if (!fromPop) backThen(1); }
$("#sIn").addEventListener("input", () => { clearTimeout(sT); sT = setTimeout(runSearch, 280); });
async function runSearch() {
  const q = $("#sIn").value.trim(), out = $("#sOut"); out.textContent = "";
  if (q.length < 2) return;
  const ql = q.toLowerCase();
  const [worlds, people] = await Promise.all([cached("/api/worlds"), cached("/api/people")]);
  if (q !== $("#sIn").value.trim()) return;
  const W = worlds.filter(w => w.name.toLowerCase().includes(ql)).slice(0, 8), P = people.filter(p => p.name.toLowerCase().includes(ql)).slice(0, 8);
  const go = fn => () => { $("#search").classList.remove("open"); $("#sIn").blur(); backThen(1, fn); };
  if (W.length) { out.append(section("Worlds")); const s = el("div", "strip"); for (const w of W) s.append(mini(w.cover, null, w.name, n(w.n, "photo"), go(() => openWorld(w)))); out.append(s); }
  if (P.length) { out.append(section("People")); const f = el("div", "faces"); for (const p of P) { const b = el("button", "face"); const im = el("div", "im"); if (p.cover) im.append(img("/t/" + p.cover)); b.append(im, el("b", null, p.name)); b.onclick = go(() => openPerson(p)); f.append(b); } out.append(f); }
  out.append(section("Photos"));
  const r = el("button", "wide"); r.append(icon("search", 18), el("span", null, "Every photo matching “" + q + "”"));
  r.onclick = go(() => openList("“" + q + "”", "q=" + encodeURIComponent(q)));
  out.append(r);
}

// ---------- wiring ----------
const pill = el("div"); pill.id = "tabpill"; $("#tabs").append(pill);
function placePill() {
  const b = $("#tabs button.on"); if (!b) return;
  pill.style.width = (b.offsetWidth - 8) + "px"; pill.style.transform = "translateX(" + (b.offsetLeft + 4) + "px)";
}
window.addEventListener("resize", placePill);
for (const [key, label, ic] of TABS) {
  const b = el("button"); b.dataset.tab = key; b.append(icon(ic, 22), el("span", null, label));
  b.onclick = () => { if (tab === key && stack.length === 1) window.scrollTo({top: 0, behavior: "smooth"}); else setTab(key); };
  $("#tabs").append(b);
}
setIcon($("#back"), "back", 24); setIcon($("#bSearch"), "search"); setIcon($("#bLook"), "sliders");
$("#bLook").onclick = lookSheet; setIcon($("#bCols"), "grid"); setIcon($("#bSel"), "select");
setIcon($("#selX"), "x"); setIcon($("#vClose"), "x", 24); setIcon($("#vPlay"), "play"); setIcon($("#vInfo"), "info");
setIcon($("#vDl"), "download"); setIcon($("#vPrev"), "back"); setIcon($("#vNext"), "next"); setIcon($("#sBack"), "back", 24);
$("#back").onclick = () => history.back();
$("#bSearch").onclick = openSearch;
$("#sBack").onclick = () => closeSearch();
$("#bCols").onclick = () => { cols = cols >= 5 ? 2 : cols + 1; try { localStorage.setItem("cols", cols); } catch (e) {} applyCols(); toast(cols + " per row"); };
$("#bSel").onclick = () => { if (selecting) endSelect(); else { startSelect(); toast("Tap photos to pick them"); } };
$("#selX").onclick = endSelect;
$("#selDl").onclick = zipSheet;
$("#selFav").onclick = async () => {
  const ids = [...picked]; if (!ids.length) return toast("Tap the photos first.");
  const items = lists().flatMap(L => L.items).filter(it => picked.has(it.id));
  const on = !items.every(it => it.f);
  try { await post("fav", {ids, on}); ids.forEach(id => markFav(id, on)); toast(on ? "Added to favorites" : "Removed from favorites"); endSelect(); } catch (e) {}
};
$("#selAlb").onclick = () => { const ids = [...picked]; if (!ids.length) return toast("Tap the photos first."); albumPicker(ids); };
$("#selDel").onclick = async () => { const ids = [...picked]; if (!ids.length) return toast("Tap the photos first."); await recycle(ids, false); endSelect(); };
$("#vFav").onclick = () => { const it = V.L.items[V.i]; if (it) toggleFav(it); };
setIcon($("#selFav"), "star"); setIcon($("#selAlb"), "layers"); setIcon($("#selDel"), "trash"); setIcon($("#selDl"), "download");
syncEdit();
api("/api/info").then(i => { EDIT = !!i.edit; syncEdit(); }).catch(() => {});
applyLook();
if (CYBER && !sessionStorage.getItem("booted")) { sessionStorage.setItem("booted", "1"); $("#boot").classList.add("run"); setTimeout(() => $("#boot").remove(), 1100); }
setTab("home");
</script></body></html>
"""
