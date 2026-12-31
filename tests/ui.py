"""Exercise the embedded UI without opening a mic or injecting keystrokes into other apps."""
import json
from pathlib import Path
from playwright.sync_api import sync_playwright

root = Path(__file__).resolve().parents[1]
out = root / "previews"
out.mkdir(exist_ok=True)
languages = json.loads((root / "src/languages.json").read_text(encoding="utf8"))
config = dict(language="auto", favorites=["en","hi"], talk=dict(mods=1,vk=81),
              cycle=dict(mods=1,vk=76), hold=True, insert=True, overlay=True,
              history=False, low_cpu=True, reduce_motion=False, style="natural",
              mic="", words=[], rules=[])

with sync_playwright() as pw:
    browser = pw.chromium.launch(args=["--enable-unsafe-swiftshader"])
    page = browser.new_page(viewport={"width":1000,"height":680})
    errors = []
    page.on("pageerror", lambda err: errors.append(str(err)))
    page.on("console", lambda msg: print(msg.type, msg.text[:240]) if msg.type in ("warning", "error") else None)
    page.set_default_timeout(5000)
    page.add_init_script("""window.calls = []; window.ipc={postMessage:raw=>{
        const data=JSON.parse(raw); calls.push(data);
        if(data.action==='save')window.swar({type:'settings', settings:data.settings});
    }};""")
    page.goto((root / "web/index.html").as_uri())
    def emit(kind, **values):
        page.evaluate("event=>window.swar(event)",dict(type=kind,**values))
    def shot(name):
        page.wait_for_timeout(470)
        page.screenshot(path=out / f"{name}.png", omit_background=True)
    emit("init",languages=languages,settings=config,history=[],devices=[[0,"Headset microphone"]])
    shot("dictation")
    page.click("#language")
    page.click("#chooser button:last-child")
    assert page.locator(".lang").count()==len(languages)+2
    page.fill("#find-language","Hindi")
    assert page.locator(".lang").count()==2
    page.locator(".pick").last.click()
    page.fill("#find-language","")
    shot("languages")
    page.click('[data-page="settings"]')
    page.click('[data-key="talk"]')
    page.keyboard.press("Alt+Shift+R")
    assert page.evaluate("cfg.talk")==dict(vk=82,mods=5)
    page.click('[data-hold="false"]')
    assert page.evaluate("cfg.hold") is False
    shot("settings")
    page.click('[data-page="words"]')
    page.fill("#spoken","AniPlix")
    page.click("#word-form button")
    assert page.evaluate("cfg.words")==["AniPlix"]
    page.click('[data-tab="rules"]')
    page.fill("#spoken","my signature")
    page.fill("#written","Kind regards")
    page.click("#word-form button")
    assert page.evaluate("cfg.rules[0].written")=="Kind regards"
    page.click('[data-page="history"]')
    emit("history",items=[dict(at=1000,language="hi",duration=2900,text="नमस्ते दुनिया। <img onerror=alert(1)>")])
    assert page.locator("img").count()==0
    page.click("#clear")
    page.click("#no")
    page.click('[data-page="dictate"]')
    page.set_viewport_size({"width":740,"height":510})
    page.click("#record")
    assert page.evaluate("calls.at(-1).action")=="toggle"
    emit("start",escape=True)
    emit("level",value=.6)
    emit("preview",language="hi-Deva",text="नमस्ते दुनिया। आज हम एक नया ऐप बना रहे हैं।")
    shot("listening")
    emit("processing")
    emit("done",entry=dict(language="hi-Deva",text="नमस्ते दुनिया।",duration=4090))
    page.click("#copy")
    assert page.evaluate("calls.at(-1).text")=="नमस्ते दुनिया।"
    emit("start",escape=True)
    emit("cancel",text="Cancelled")
    assert page.input_value("#transcript")=="नमस्ते दुनिया।"
    page.set_viewport_size({"width":516,"height":138})
    html=(root / "web/index.html").read_text(encoding="utf8").replace('data-view="main"','data-view="hud"')
    page.route("**/index.html",lambda route: route.fulfill(body=html,content_type="text/html"))
    page.reload()
    assert page.evaluate("hud")
    def check_region(full, expected):
        report = page.evaluate("calls.filter(c=>c.action==='hudBounds').at(-1)")
        assert report["full"] is full
        bounds = [round(n*size) for n,size in zip(report["bounds"], [516,138,516,138,516])]
        assert bounds == expected, bounds
    emit("start",escape=True)
    emit("level",value=.55)
    check_region(True, [16,24,500,126,27])
    reports = page.evaluate("calls.filter(c=>c.action==='hudBounds').length")
    def bar_position():
        return page.evaluate("""() => ['capsule','live-status','mini-meter','mini-time'].map(id=>{
            const r=document.getElementById(id).getBoundingClientRect();
            return [r.left, r.top, r.width, r.height];
        })""")
    initial = bar_position()
    for i, draft in enumerate(["", "hello", "hello " * 32, "", "नमस्ते", "आज हम " * 28, "hello"]):
        emit("level",value=(i%4)/3)
        emit("preview",language="hi" if i>2 else "en",text=draft)
        assert bar_position() == initial, "HUD moved when preview changed"
        if i == 3:
            assert page.inner_text("#live").strip(), "Empty recheck cleared the live preview"
    assert page.evaluate("calls.filter(c=>c.action==='hudBounds').length") == reports
    emit("start",escape=True)
    assert page.inner_text("#live") == "hello", "Repeated start reset the existing hold"
    emit("preview",language="hi",text="आज हम Swar का live preview देख रहे हैं।")
    shot("overlay")
    emit("processing")
    assert bar_position() == initial
    emit("cancel",text="No speech detected")
    check_region(False, [138,76,378,126,27])
    assert page.inner_text("#live") == ""
    emit("start",escape=True)
    check_region(True, [16,24,500,126,27])
    assert bar_position() == initial
    assert not errors,errors
    browser.close()
    print("UI checks passed")
