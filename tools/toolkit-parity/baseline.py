"""Capture the actual pre-redesign library in a separate Cargo package.
Changes in the temporary tree are limited to build metadata and test callers.
No workspace checkout or changes to the old controls are necessary.
"""
from pathlib import Path
import io
import os
import re
import shutil
import subprocess
from zipfile import ZipFile

TOOLS = Path(__file__).resolve().parent
ROOT = TOOLS.parents[1]
REV = "82579ffcb97509bd9f21f4aa121cd1b83f7820c4"
OUT = ROOT / "target" / "toolkit-parity"
WORK = OUT / "before-source"
UI = Path("src/fluent-gpui-gallery")


def adapt(s):
    # Both programs use the same input data. Use the closest available builder
    # for properties that have no equivalent in the earlier release.
    s = re.sub(r'if self.name == "RichSuggestBox" && i >= 6 \{.*?} else \{\s*s.set_text_silent\(text, cx\);\s*}',
               's.set_text_silent(text,cx);', s, flags=re.S)
    s = re.sub(r'\.angles\(-150\., 150\.\).*?\.needle\(GaugeNeedle \{.*?\}\)',
               '.arc(120.,300.).ticks(16)', s, flags=re.S)
    s = re.sub(r'\.(header|description|prefixes|query_icon)\("[^"]*"\)', '', s)
    s = re.sub(r'\.thumb_placement\(if i == 7 .*?\}\)', '', s, flags=re.S)
    s = re.sub(r'\.items_stretch\(if i < 12 .*?\}\)', '', s, flags=re.S)
    s = re.sub(r'\.contextual\(title == "Picture Format"\)', '', s)
    s = s.replace('fluent_gpui_components::typography::winui_text_features()',
                  'gpui::FontFeatures(std::sync::Arc::new(vec![("tnum".into(),1),("kern".into(),1)]))')
    s = s.replace('.padding(44.)','').replace('.viewport_height(272.)','')
    s = s.replace('.items_source(1..=2 + i, |k| format!("Document {k}.md"))',
                  '.children((1..=2+i).map(|k| format!("Document {k}.md")))')
    s = s.replace('GridSplitter::new("grip")','grid_splitter("grip", n, 508.-n)')
    s = s.replace('.column_splitter(1, grip)', '.cell(0, 1, grip)')
    # The earlier interface can transform an SVG; supply two independent
    # monochrome SVG layers for the card and its label.
    s = re.sub(r'l\.surface\(\).*?\n            }\)', '''div().relative().size_full()
        .child(div().absolute().inset_0().child(l.svg("old-card.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="180" height="42"><rect width="180" height="42" rx="4"/></svg>"#.as_slice(),rgb(PALETTE[0]).into())))
        .child(div().absolute().inset_0().child(l.svg("old-text.svg",
            br#"<svg xmlns="http://www.w3.org/2000/svg" width="180" height="42"><text x="12" y="25.9" font-size="14" font-family="Segoe UI">Layout Fixed Size.</text></svg>"#.as_slice(),rgb(0x192b3a).into())))
    })''',s,flags=re.S)
    return s


def main():
    archive = subprocess.check_output(["git","archive","--format=zip",REV,"Cargo.toml","Cargo.lock","src","branding"],cwd=ROOT)
    with ZipFile(io.BytesIO(archive)) as z:
        z.extractall(WORK)
    old = WORK / UI
    manifest = WORK / "src/fluent-gpui-components/Cargo.toml"
    manifest.write_text(manifest.read_text().replace('name = "fluent-gpui-components"','name = "fluent-gpui-before"'), encoding="utf8")
    toml = (ROOT / UI / "Cargo.toml").read_text(encoding="utf8")
    toml = toml.replace('name = "fluent-gpui-gallery"', 'name = "gallery-before"')
    toml = toml.replace("fluent-gpui-components = {", 'fluent-gpui-components = { package = "fluent-gpui-before",')
    (old/"Cargo.toml").write_text(toml,encoding="utf8")
    for src in [TOOLS/"inputs.json", TOOLS/"cases.tsv", TOOLS/"extra.tsv",ROOT/UI/"assets/Owl.jpg",ROOT/UI/"visual_tests/toolkit.rs"]:
        target = WORK / src.relative_to(ROOT)
        target.parent.mkdir(parents=True,exist_ok=True)
        shutil.copyfile(src,target)
    capture = old/"visual_tests/toolkit.rs"
    capture.write_text(capture.read_text(encoding="utf8").replace("crate::init_gallery(cx);",
                       "fluent_gpui_components::init(cx);"), encoding="utf8")
    test = old/"visual_tests.rs"
    code = test.read_text(encoding="utf8").replace("mod media;","mod media;\nmod toolkit;")
    code = code.replace("fn render_gallery_evidence() {",'''fn render_gallery_evidence() {
        if let Some(dir)=std::env::var_os("FLUENT_TOOLKIT_FRAMES"){toolkit::run(dir.into());return;}
    ''')
    test.write_text(code,encoding="utf8")
    scenes = old/"visual_tests/toolkit/scenes.rs"
    scenes.parent.mkdir(exist_ok=True)
    source = (ROOT/UI/"visual_tests/toolkit/scenes.rs").read_text(encoding="utf8")
    # Additional controls have no counterpart in 82579ff.
    source = source.replace('mod extra;', '').replace('_ => self.extra(),', 'name => panic!("Unknown baseline fixture {name}"),')
    source = re.sub(r'self\.prepare_extra\(w,\s*cx\);', '', source)
    signal = (ROOT/UI/"pages/camera.rs").read_text(encoding="utf8")
    signal = signal[signal.index("pub(crate) fn signal("):signal.index("pub fn render(")]
    scenes.write_text(adapt(source).replace("crate::pages::camera::signal","signal")+"\n"+signal,encoding="utf8")
    env = dict(os.environ, FLUENT_TOOLKIT_FRAMES=str(OUT/"baseline"),CARGO_TARGET_DIR=str(ROOT/"target"))
    env.pop("FLUENT_EXTRA_CONTROLS", None)
    subprocess.run(["cargo","test","--offline","--workspace","--bin","gallery-before","-j","2","--message-format","short",
                    "render_gallery_evidence","--","--ignored","--nocapture"],cwd=WORK,env=env,check=True)


if __name__=="__main__":
    main()
