"use strict";
const $ = id => document.getElementById(id);
const payload = JSON.parse($("payload").textContent);
$("payload").remove();
const items = payload.dataset;
const byName = new Map(items.map((item, i) => [item.key, {...item, i}]));
const [width, height] = payload.size;
const dialogOpen = () => $("info").open || $("tableDialog").open;
const storageKey = "fluent-toolkit-review-" + payload.revision;
const names = {pending:"待验收", pass:"通过", adjust:"需调整"};
const modes = ["compare", "changes", "gpui", "wipe", "diff", "replay"];
const data = {};
let group = "all", mode = "compare", theme = "light";
let active, seq = [], pos = 0, elapsed = 0, last = 0, playing = true;
let generation = 0, urls = [], sources = [], ready = false;
let canDecode = "ImageDecoder" in window;
try {
  Object.assign(data, JSON.parse(localStorage.getItem(storageKey) || "{}"));
} catch {}
const review = key => data[key] ??= {verdict:"pending", note:""};
const pad = n => String(n).padStart(2, "0");
const marks = {pending:"", pass:"✓", adjust:"!"};

function choose(id, value) {
  for (const b of $(id).querySelectorAll("[data-value]"))
    b.setAttribute("aria-pressed", String(b.dataset.value === value));
}
function buttons(id, fn) {
  $(id).addEventListener("click", e => {
    const b = e.target.closest("button[data-value]");
    if (b && !b.disabled) fn(b.dataset.value);
  });
}
function nav() {
  const filter = $("search").value.trim().toLowerCase();
  const previous = $("list").scrollTop;
  choose("groups", group);
  const list = document.createDocumentFragment();
  let lastGroup;
  for (const item of items) {
    if (group !== "all" && item.group !== group) continue;
    if (!(item.key + item.title).toLowerCase().includes(filter)) continue;
    if (item.group !== lastGroup) {
      const h = document.createElement("h3");
      h.textContent = item.group;
      list.append(h);
      lastGroup = item.group;
    }
    const b = document.createElement("button");
    b.dataset.key = item.key;
    b.textContent = item.key;
    b.setAttribute("aria-current", String(item.key === active?.key));
    const mark = document.createElement("span");
    mark.className = "mark";
    b.append(mark);
    b.onclick = () => {
      if (item.key === active?.key) return;
      navigate(item.key);
    };
    list.append(b);
  }
  if (!list.childElementCount) {
    const h = document.createElement("h3");
    h.textContent = "无匹配控件";
    list.append(h);
  }
  $("list").replaceChildren(list);
  $("list").scrollTop = previous;
  tally();
}
function tally() {
  for (const b of $("list").querySelectorAll("[data-key]")) {
    const verdict = review(b.dataset.key).verdict;
    b.title = b.dataset.key + " · " + names[verdict];
    b.lastChild.textContent = marks[verdict];
    b.lastChild.className = "mark " + verdict;
  }
  const count = v => items.filter(i => review(i.key).verdict === v).length;
  const ok = count("pass"), adjust = count("adjust");
  $("tally").textContent = ok + " 项通过 · " + adjust + " 项需调整";
  $("progress").max = items.length;
  $("progress").value = ok + adjust;
  $("summary").textContent = "已验收 " + (ok + adjust) + " / " + items.length;
}
function save() {
  const item = review(active.key);
  item.view = {mode, theme:mode === "replay" ? "light" : theme, frame:pos + 1};
  try {
    localStorage.setItem(storageKey, JSON.stringify(data));
    $("saved").textContent = "已保存在本机浏览器";
  } catch {
    $("saved").textContent = "本地存储不可用，请在关闭前导出记录";
  }
}
function navigate(key = active.key, wantTheme = theme, wantMode = mode) {
  if (!byName.has(key)) key = items[0].key;
  const item = byName.get(key);
  const wasReplay = mode === "replay";
  const moved = item !== active;
  active = item;
  mode = modes.includes(wantMode) && (wantMode !== "replay" || active.replay)
    ? wantMode : "compare";
  if (!canDecode && (mode === "wipe" || mode === "diff")) mode = "compare";
  theme = wantTheme === "dark" ? "dark" : "light";
  const replay = mode === "replay";
  document.body.dataset.theme = theme;
  document.title = active.key + " · Fluent GPUI 验收";
  const hash = "#" + [key, theme, mode].join("/");
  if (location.hash !== hash) history.replaceState(null, "", hash);
  if (moved || wasReplay !== replay) {
    pos = 0;
    elapsed = 0;
    if (moved) {
      $("name").textContent = active.key;
      $("priority").textContent = active.group;
      $("ordinal").textContent = pad(active.i + 1) + " / " + items.length;
      $("check").textContent = active.look;
      $("apiText").textContent = active.detail;
      $("snippet").textContent = active.api;
      $("notes").value = review(key).note;
      $("saved").textContent = "";
      choose("verdict", review(key).verdict);
      nav();
      const current = $("list").querySelector("[aria-current=true]");
      if (current) {
        const r = current.getBoundingClientRect(), p = $("list").getBoundingClientRect();
        if (r.top < p.top || r.bottom > p.bottom) $("list").scrollTop += r.top - p.top - 52;
        if (r.left < p.left || r.right > p.right) $("list").scrollLeft += r.left - p.left - 24;
      }
    }
  }
  seq = replay ? active.events.map(evt => evt[0]) : active.times;
  $("subtitle").textContent = replay ? "Gallery 实际输入回放 · 浅色主题 · 鼠标位置以圆圈标注" : active.title;
  $("scrub").max = seq.length - 1;
  $("themes").hidden = replay;
  choose("themes", theme);
  choose("modes", mode);
  const replayButton = $("modes").querySelector('[data-value="replay"]');
  replayButton.disabled = !active.replay;
  replayButton.title = active.replay ? "打开 Gallery 操作回放" : "此控件仅有稳定状态对照";
  for (const value of ["wipe", "diff"])
    $("modes").querySelector('[data-value="' + value + '"]').disabled = !canDecode;
  const single = mode !== "compare" && mode !== "changes";
  $("secondary").hidden = single;
  $("panes").classList.toggle("single", single);
  $("panes").classList.toggle("replaying", replay);
  $("wipeBar").hidden = mode !== "wipe";
  $("leftLabel").textContent = ({
    compare:"Windows Community Toolkit", changes:"改造前 · GPUI", gpui:"Fluent GPUI",
    wipe:"左侧 Toolkit · 右侧 GPUI", diff:"RGB 绝对差", replay:"Gallery · 操作回放"
  })[mode];
  $("leftRev").textContent = ({
    compare:"141e405e", changes:"82579ff", gpui:"当前工作区",
    wipe:"拖动下方分界", diff:"黑色为相同像素", replay:"实际输入 · 浅色"
  })[mode];
  loadFrames().catch(err => {
    console.error(err);
    $("loading").textContent = "无法解码。请直接打开包内对应的 WebP 文件。";
    $("loading").hidden = false;
  });
}
function decodeBytes(base64) {
  const raw = atob(base64);
  const bytes = new Uint8Array(raw.length);
  for (let i = 0; i < raw.length; i++) bytes[i] = raw.charCodeAt(i);
  return bytes;
}
function urlFor(base64) {
  const bytes = decodeBytes(base64);
  const url = URL.createObjectURL(new Blob([bytes], {type:"image/webp"}));
  urls.push(url);
  return {url, bytes};
}
function download(label, url, filename) {
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.textContent = label;
  $("downloads").append(a);
}
function release(list) {
  for (const source of list)
    for (const {image} of source) image.close();
}
async function decode(bytes, rev) {
  const decoder = new ImageDecoder({data:bytes, type:"image/webp", preferAnimation:true});
  const frames = [];
  try {
    await decoder.tracks.ready;
    const n = decoder.tracks.selectedTrack.frameCount;
    let end = 0;
    for (let i = 0; i < n; i++) {
      if (rev !== generation) break;
      const {image} = await decoder.decode({frameIndex:i, completeFramesOnly:true});
      end += image.duration / 1000;
      frames.push({image, end});
    }
    if (rev === generation && (!n || Math.abs(end - seq.reduce((a,b) => a+b, 0)) > 1))
      throw Error("WebP timing mismatch");
    return frames;
  } catch (e) {
    release([frames]);
    throw e;
  } finally {
    decoder.close();
  }
}
async function loadFrames() {
  const rev = ++generation;
  ready = false;
  $("loading").textContent = "正在读取 WebP…";
  $("loading").hidden = false;
  $("transport").hidden = !canDecode;
  $("downloads").replaceChildren();
  release(sources);
  sources = [];
  urls.forEach(url => URL.revokeObjectURL(url));
  urls = [];
  const replay = mode === "replay";
  const keys = replay ? ["replay"] : mode === "gpui" ? ["gpui"]
     : [mode === "changes" ? "before" : "native", "gpui"];
  const paths = keys.map(name => urlFor(replay ? active.replay : active[theme].files[name]));
  for (let i = 0; i < keys.length; i++) {
    const key = keys[i];
    const label = {native:"原版", before:"改造前", gpui:"新版", replay:"操作回放"}[key];
    download(label + " WebP", paths[i].url, active.key + "-" + (replay ? "" : theme+"-") + key + ".webp");
  }
  const pair = mode === "changes" ? "changes" : "compare";
  const combined = replay ? null : urlFor(active[theme].files[pair]);
  if (combined) {
    download("并排 WebP", combined.url, active.key + "-" + theme + "-" + pair + ".webp");
  }
  for (const id of ["left","right"]) {
    $(id).hidden = !canDecode;
    $(id + "Img").hidden = canDecode;
  }
  if (!canDecode) {
    // Use one paired stream on browsers without frame-level WebP decoding.
    // Two <img> animations started separately can drift or get out of phase.
    const paired = mode === "compare" || mode === "changes";
    $("secondary").hidden = true;
    $("panes").classList.add("single");
    if (paired) {
      $("leftLabel").textContent = mode === "changes" ? "改造前与新版" : "Windows Community Toolkit 与 Fluent GPUI";
      $("leftRev").textContent = "并排播放";
    }
    $("leftImg").onload = () => $("panes").style.setProperty("--w", $("leftImg").naturalWidth + "px");
    $("leftImg").src = paired ? combined.url : paths[0].url;
    $("metric").textContent = "此浏览器使用原生播放。逐帧或叠层查看请使用新版 Edge 或 Chrome。";
    $("loading").hidden = true;
    return;
  }
  const decoded = [];
  try {
    for (const p of paths) {
      decoded.push(await decode(p.bytes, rev));
      if (rev !== generation) return release(decoded);
    }
  } catch (err) {
    release(decoded);
    if (rev !== generation) return;
    console.warn(err);
    canDecode = false;
    navigate(active.key, theme, ["wipe","diff"].includes(mode) ? "compare" : mode);
    return;
  }
  sources = decoded;
  const img = sources[0][0].image;
  $("panes").style.setProperty("--w", img.displayWidth+"px");
  for (const id of ["left","right"]) {
    $(id).width = img.displayWidth;
    $(id).height = img.displayHeight;
  }
  $("loading").hidden = true;
  ready = true;
  last = performance.now();
  paint();
}
function paint() {
  if (!ready) return;
  const start = seq.slice(0,pos).reduce((a,b)=>a+b,0);
  const frames = sources.map(s => (s.find(f => f.end > start) ?? s.at(-1)).image);
  const a = $("left").getContext("2d",{alpha:false});
  a.drawImage(frames[0], 0, 0);
  if (mode === "wipe") {
    const x = Math.round(width * Number($("wipe").value) / 100);
    a.save();
    a.beginPath(); a.rect(x,0,width-x,height); a.clip();
    a.drawImage(frames[1], 0, 0);
    a.restore();
    if (x > 0 && x < width) {
      a.fillStyle = "#008ac8";
      a.fillRect(x-1,0,2,height);
    }
  } else if (mode === "diff") {
    a.save();
    a.globalCompositeOperation = "difference";
    a.drawImage(frames[1], 0, 0);
    a.restore();
  } else if (frames.length > 1) {
    $("right").getContext("2d",{alpha:false}).drawImage(frames[1], 0, 0);
  }
  $("scrub").value = pos;
  $("counter").textContent = pad(pos+1) + " / " + pad(seq.length);
  if (mode === "replay") {
    const [ms,action,x,y] = active.events[pos];
    $("metric").title = "在 Gallery 中派发的输入事件";
    $("metric").textContent = action + (x < 0 ? "" : "  (" + x + ", " + y + ")") + "  ·  " + ms + " ms";
  } else if (mode === "changes") {
    const [, , , before, after] = active[theme].metrics[pos];
    $("metric").textContent = "同一区域与原版的平均色差　改造前 " + before.toFixed(2) + "　新版 " + after.toFixed(2);
    $("metric").title = "取原版、改造前和新版的前景并集。旧接口缺少的配置使用最接近的旧实现。";
  } else {
    const [mae, over, edge] = active[theme].metrics[pos];
    $("metric").textContent = "原版与新版　平均色差 " + mae.toFixed(2) + "　外框偏差 " + edge + " px";
    $("metric").title = "前景中任一通道相差超过 32 的像素占 " + over.toFixed(2) + "%";
  }
}
function play(value) {
  playing = value;
  last = performance.now();
  $("play").textContent = playing ? "暂停" : "播放";
}
function seek(i) {
  play(false);
  elapsed = 0;
  pos = (i + seq.length) % seq.length;
  paint();
}
function tick(now) {
  if (playing && ready && !document.hidden && !dialogOpen()) {
    elapsed += Math.max(0, Math.min(250, now-last)) * Number($("rate").value);
    const old = pos;
    while (elapsed >= seq[pos]) {
      elapsed -= seq[pos];
      pos = (pos+1) % seq.length;
    }
    if (pos !== old) paint();
  }
  last = now;
  requestAnimationFrame(tick);
}
$("method").textContent = items.length + " 个控件，" + payload.clips + " 个经逐帧解码核验的无损 WebP。"
  + "每侧 " + width + " × " + height + " 像素，系统缩放 " + (payload.dpi * 100).toFixed() + "%。";
function overview() {
  let pairs=0, edge=0, operations=0;
  $("stats").replaceChildren();
  for (const item of items) {
    let before=0, after=0, maxEdge=0, worst=-1, scene, step;
    for (const theme of ["light","dark"]) {
      item[theme].metrics.forEach(([mae, , offset, oldValue, currentValue], i) => {
        before += oldValue;
        after += currentValue;
        maxEdge = Math.max(maxEdge,offset);
        if (mae > worst) {
          worst = mae;
          scene = theme;
          step = i;
        }
      });
    }
    const n = item.times.length * 2;
    pairs += n;
    edge = Math.max(edge, maxEdge);
    operations += item.events?.length ?? 0;
    const row = document.createElement("tr");
    for (const label of [item.key, (before/n).toFixed(2), (after/n).toFixed(2), maxEdge+" px"]) {
      const cell = document.createElement("td");
      cell.textContent = label;
      row.append(cell);
    }
    const td = document.createElement("td");
    const go = document.createElement("button");
    go.type = "button";
    go.disabled = !canDecode;
    go.title = "双侧前景平均色差 " + worst.toFixed(2);
    go.textContent = (scene==="dark" ? "深色" : "浅色") + " · " + pad(step+1);
    go.onclick = () => {
      $("tableDialog").close();
      $("search").value = "";
      group = "all";
      play(false);
      navigate(item.key,scene,"compare");
      nav();
      seek(step);
      $("viewport").scrollIntoView({block:"nearest"});
    };
    td.append(go);
    row.append(td);
    $("stats").append(row);
  }
  $("aggregate").textContent = items.length + " 个控件  ·  " + pairs + " 组对照  ·  " + operations +
    " 个实际输入采样  ·  最大外框偏差 " + edge + " px";
  $("tableDialog").showModal();
}
$("overview").onclick = overview;
$("guide").onclick = () => {
  // file:// documents cannot reliably download sibling files. Keep these
  // three URLs for the lifetime of the offline document, across all controls.
  if (!$("csv").href.startsWith("blob:")) {
    for (const [id, bytes, type] of [["reelLight",payload.reels.light,"image/webp"],
        ["reelDark",payload.reels.dark,"image/webp"],["csv",payload.csv,"text/csv"]]) {
      $(id).href = URL.createObjectURL(new Blob([decodeBytes(bytes)],{type}));
    }
  }
  $("info").showModal();
};
$("play").onclick = () => play(!playing);
$("prev").onclick = () => seek(pos-1);
$("next").onclick = () => seek(pos+1);
$("scrub").oninput = e => seek(Number(e.target.value));
$("wipe").oninput = paint;
$("zoom").onclick = () => {
  const zoom = $("viewport").classList.toggle("zoom");
  $("zoom").textContent = zoom ? "适应窗口" : "原始尺寸";
  $("zoom").setAttribute("aria-pressed", String(zoom));
};
$("search").oninput = nav;
buttons("groups", value => {group = value; nav()});
buttons("themes", value => {if (value !== theme) navigate(active.key, value)});
buttons("modes", value => {if (value !== mode) navigate(active.key, theme, value)});
buttons("verdict", value => {
  review(active.key).verdict = value;
  save();
  choose("verdict", value);
  tally();
});
$("notes").onfocus = () => play(false);
$("notes").oninput = e => {
  review(active.key).note = e.target.value;
  save();
};
$("export").onclick = () => {
  const records = items.map(i => ({control:i.key, group:i.group, ...review(i.key)}));
  const report = {toolkit:"141e405e", before:"82579ff", revision:payload.revision,
    exported:new Date().toISOString(), records};
  const blob = new Blob([JSON.stringify(report,null,2)], {type:"application/json;charset=utf-8"});
  const a = document.createElement("a");
  a.href = URL.createObjectURL(blob);
  a.download = "Fluent-GPUI-review-" + payload.revision + ".json";
  a.click();
  setTimeout(() => URL.revokeObjectURL(a.href), 5000);
};
document.addEventListener("keydown", e => {
  if (dialogOpen() || !ready || e.altKey || e.metaKey || e.ctrlKey
      || /INPUT|TEXTAREA|SELECT/.test(e.target.tagName)) return;
  if (e.key === "ArrowLeft") seek(pos-1);
  else if (e.key === "ArrowRight") seek(pos+1);
  else if (e.key === " " && e.target.tagName !== "BUTTON") play(!playing);
  else return;
  e.preventDefault();
});
const route = () => navigate(...location.hash.slice(1).split("/"));
window.addEventListener("hashchange", route);
route();
requestAnimationFrame(tick);
