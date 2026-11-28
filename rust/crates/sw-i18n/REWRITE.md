# Rewritten strings

Sentences only (hints, explanations, toasts, errors, dialog body text). Short UI labels, button/menu/tab/result names, text printed into PDFs (`ai.line`, `ai.rights`, `st.p.*`) and the example-card headlines were left alone. Placeholders, numbers, `**bold**` marks and quoted UI names are unchanged; `tests/html_parity.rs` checks placeholders, numbers and bold against `web/pdf-editor.html`.

Korean: 21 of 342 candidate sentences rewritten with the `humanize-korean` skill (heavy route: diagnosis, rewrite, finalize; change rate 0.6%, register kept per string). One local fix after review: `insp.allDone` / `@a` say `{n}개 쪽의 같은 위치에` instead of the skill's `쪽에 같은 위치에`.
English: 12 of 305 candidate sentences rewritten with the `humanizer` skill (mostly hidden subjects, clumsy passives, one sales phrase, one run-on).

The web app (`web/pdf-editor.html`) still has the old wording; port these back if both apps should read the same.

## 한국어

| key | before | after |
|---|---|---|
| `store.disk` | 보관함 사본, 작업 내용, 서명·도장은 이 {pc}에 저장됩니다. {fm}의 원본과 저장한 파일과는 따로 관리됩니다. | 보관함 사본, 작업 내용, 서명·도장은 이 {pc}에 저장됩니다. {fm}의 원본이나 저장한 파일과는 따로 보관됩니다. |
| `home.sub.empty` | 서명할 PDF를 열거나, 하던 작업을 이어서 하세요. | 서명할 PDF를 열거나 하던 작업을 이어서 하세요. |
| `perm.p` | PDF와 이미지를 마지막으로 연 폴더를 기억하고, 원본 옆에 바로 저장하며, {fm}에서 파일이 옮겨지거나 바뀐 것을 알려 줍니다. 파일은 이 {pc} 밖으로 나가지 않습니다. | PDF와 이미지를 마지막으로 연 폴더를 기억하고, 원본 옆에 바로 저장하며, {fm}에서 파일을 옮기거나 바꾸면 알려 줍니다. 파일은 이 {pc} 밖으로 나가지 않습니다. |
| `drop.editor` | PDF는 열고, 이미지는 놓은 자리에 붙입니다 | PDF는 열고 이미지는 놓은 자리에 붙입니다 |
| `drop.home` | PDF는 열고, 이미지는 보관함에 넣습니다 | PDF는 열고 이미지는 보관함에 넣습니다 |
| `insp.allDone` | {n}개 쪽에 같은 위치로 넣었습니다. ⌘Z로 되돌릴 수 있습니다. | {n}개 쪽의 같은 위치에 넣었습니다. ⌘Z로 되돌릴 수 있습니다. |
| `save.hint` | 고른 위치에 서명을 넣은 새 PDF가 만들어집니다. 원본 PDF와 보관함의 작업 내용은 그대로입니다. | 고른 위치에 서명을 넣은 새 PDF가 생깁니다. 원본 PDF와 보관함의 작업 내용은 그대로입니다. |
| `save.existsChanged` | 이 파일은 마지막으로 저장한 뒤 앱 밖에서 수정되었습니다. 덮어쓰면 그 수정 내용이 사라집니다. 다른 이름을 권합니다. | 이 파일은 마지막으로 저장한 뒤 앱 밖에서 수정되었습니다. 덮어쓰면 그 수정 내용이 사라집니다. 다른 이름으로 저장하길 권합니다. |
| `reveal.fail` | {fm}에서 보여 주지 못했습니다. | {fm}에서 파일 위치를 열지 못했습니다. |
| `save.seal.explain` | 봉인한 뒤 누가 파일을 고치면, 받는 사람이 ‘봉인 확인’으로 바로 알 수 있습니다. | 봉인한 뒤 누가 파일을 고치면 받는 사람이 ‘봉인 확인’으로 바로 알 수 있습니다. |
| `ai.opt.explain` | 이 파일을 AI 학습이나 분석에 쓰지 말라는 뜻을 기계가 읽는 형태로 파일 안에 적어 둡니다. 이를 존중하는 도구와 유럽연합의 데이터 마이닝 규정이 인정하는 권리 표시일 뿐 잠금은 아니고, 봉인해서 저장하면 누가 지웠을 때 티가 납니다. | 이 파일을 AI 학습이나 분석에 쓰지 말라는 뜻을 기계가 읽는 형태로 파일 안에 적어 둡니다. 이 표시를 존중하는 도구와 유럽연합의 데이터 마이닝 규정이 인정하는 권리 표시일 뿐 잠금은 아닙니다. 봉인해서 저장하면 누가 지웠을 때 티가 납니다. |
| `ai.v.covered` | 봉인이 이 표시까지 지키고 있어서, 누가 지우면 봉인이 깨집니다. | 봉인이 이 표시까지 지키고 있어서 누가 지우면 봉인이 깨집니다. |
| `ai.v.changed` | 봉인한 뒤에 파일이 바뀌어서, 봉인이 이 표시를 지켜 준다고 말할 수 없습니다. | 봉인한 뒤에 파일이 바뀌어서 봉인이 이 표시를 지켜 준다고 말할 수 없습니다. |
| `trust.ask` | 누구의 봉인인지 이름을 적어 주세요. 그 사람과 전화나 직접 만나 지문을 맞춰 본 다음에만 믿으세요. | 누구의 봉인인지 이름을 적어 주세요. 그 사람과 전화로 이야기하거나 직접 만나 지문을 맞춰 본 다음에만 믿으세요. |
| `log.hint` | 봉인해서 저장한 파일과 ‘쓸 때마다 기록’을 켠 서명이나 도장을 넣은 파일이 이 기기에만 기록됩니다. 최근 1,000건까지 남습니다. | 봉인해서 저장한 파일은 이 기기에만 기록됩니다. ‘쓸 때마다 기록’을 켠 서명이나 도장이 들어간 파일도 마찬가지입니다. 최근 1,000건까지 남습니다. |
| `about.seal` | 봉인해서 저장하면, 받은 뒤 누가 파일을 고쳤는지 바로 알 수 있습니다. | 봉인해서 저장하면 받은 뒤 누가 파일을 고쳤는지 바로 알 수 있습니다. |
| `save.tf.explain` | 복사해 붙이기, 검색, PDF의 글자를 읽는 AI 도구는 아무것도 얻지 못하지만, 카메라나 글자 인식(OCR), 그림을 읽는 AI는 여전히 읽을 수 있고 화면 읽기 프로그램은 읽지 못합니다. | 복사해 붙이기나 검색, PDF의 글자를 읽는 AI 도구로는 아무것도 얻을 수 없습니다. 하지만 카메라나 글자 인식(OCR), 그림을 읽는 AI는 여전히 읽을 수 있습니다. 화면 읽기 프로그램은 읽지 못합니다. |
| `ex.noai.p` | AI 사용 거부 표시를 넣어 봉인하면, 봉인 확인에서 표시가 그대로인지 보여요. | AI 사용 거부 표시를 넣어 봉인하면 봉인 확인에서 표시가 그대로인지 알 수 있어요. |
| `store.mobile` | 보관함 사본, 작업 내용, 서명·도장은 이 기기의 앱 저장 공간에 있습니다. {fm}의 원본과 저장한 파일과는 따로 관리되고, 앱을 삭제하면 함께 지워집니다. 봉인 정보는 미리 백업해 두세요. | 보관함 사본, 작업 내용, 서명·도장은 이 기기의 앱 저장 공간에 있습니다. {fm}의 원본이나 저장한 파일과는 따로 보관되고 앱을 삭제하면 함께 지워집니다. 봉인 정보는 미리 백업해 두세요. |
| `save.hint@a` | 고른 폴더에, 폴더를 고르지 않았다면 저장할 때 고른 곳에 서명을 넣은 새 PDF가 만들어집니다. 원본 PDF와 보관함의 작업 내용은 그대로입니다. | 서명을 넣은 새 PDF가 고른 폴더에 생깁니다. 폴더를 고르지 않았다면 저장할 때 고른 곳에 생깁니다. 원본 PDF와 보관함의 작업 내용은 그대로입니다. |
| `insp.allDone@a` | {n}개 쪽에 같은 위치로 넣었습니다. 실행 취소로 되돌릴 수 있습니다. | {n}개 쪽의 같은 위치에 넣었습니다. 실행 취소로 되돌릴 수 있습니다. |

## English

| key | before | after |
|---|---|---|
| `lib.hint.editor` | Click an item to place it on the page in view, or drag it onto a page. The last size you used is remembered. | Click an item to place it on the page in view, or drag it onto a page. The app remembers the last size you used. |
| `perm.b` | Allow file access for a smoother experience.  | File access makes the app easier to use.  |
| `save.hint` | A new PDF with your signatures is created in the chosen folder. The original PDF and your work in the Library stay as they are. | A new PDF with your signatures goes into the chosen folder. The original PDF and your work in the Library stay as they are. |
| `save.hint@a` | A new PDF with your signatures is created in the chosen folder or, if you haven't chosen one, where you pick when saving. The original PDF and your work in the Library stay as they are. | A new PDF with your signatures goes into the chosen folder. If you haven't chosen one, you pick the place when you save. The original PDF and your work in the Library stay as they are. |
| `bar.fileNoAccess` | Allow it to be told when it changes outside the app. | Allow access and Sealworks will tell you when it changes outside the app. |
| `access.granted` | Access granted. Sealworks keeps checking this file, also next time. | Access granted. Sealworks will keep checking this file, including after you quit and reopen it. |
| `st.wm.hint` | It covers the whole page, so it isn't moved or resized. You can choose how strong it is and its color. | It covers the whole page, so you can't move or resize it. You can choose its strength and color. |
| `form.scan` | This looks like a scan without text, so the same document is recognized by its page sizes only. | This looks like a scan without text, so Sealworks can only recognize the same document by its page sizes. |
| `form.what` | Saves where the items on this document go, with their fields, as a form. When the same document opens again, you'll be offered the form. | Saves the positions and fields of the items on this document as a form. When you open the same document again, Sealworks offers the form. |
| `ks.insp.hint` | The person signing fills this in, in sign here mode. It isn't in files you save the usual way. | In sign here mode, the person signing fills this in. Files you save the usual way don't include it. |
| `save.tf.explain` | Copy and paste, search and AI tools that read a PDF's text get nothing, but a camera, OCR or an AI that reads images can still read the picture, and screen readers can't read it either. | Copy and paste, search, and AI tools that read a PDF's text get nothing from it. A camera, OCR, or an AI that reads images can still read the picture. Screen readers can't read it either. |
| `pages.copyFail` | Couldn't keep the changed pages in the Library, so nothing was changed. | Couldn't save the changed pages to the Library. The document is unchanged. |
