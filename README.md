<div align="center">

# Sealworks

**Put your signature and stamp on a PDF, cover what shouldn't go out, save a new copy, and seal it so any later edit shows.**

Free and source-available for Mac, Windows and Android ([Google Play](https://play.google.com/store/apps/details?id=com.falconoon.sealworks)), with the Mac App Store and Microsoft Store coming soon. You don't print, scan, upload or make an account, and your files never leave your device.

[**Download 2.0 (macOS · Windows)**](https://github.com/falcons-eyes/pdf-editor/releases/latest) · [Website](https://sealworks.falconoon.com) · [What's new](#whats-new-in-20) · [How it works](#three-steps) · [Four modes](#four-modes) · [Examples](#made-for-moments-like-these) · [Seal](#seal-tamper-evident-pdfs) · [First launch](#first-launch) · [한국어](README.ko.md)

<img src="docs/images/demo-en.gif" alt="Opening the lease a landlord emailed from the Library, dragging a signature and the date onto it, initialing every page at once, then pressing Done to save it as a new file" width="900">

</div>

## What's new in 2.1

- **Scan paper into a PDF.** On an iPhone or iPad, the document camera finds the sheet. In Sealworks Native on a Mac, take the photo with your iPhone (Continuity Camera). On Windows or a Mac, open a photo and line up the paper's four corners. Each sheet becomes a straight page you can sign and seal right away.
- **Find words in the document.** ⌘F / Ctrl+F opens a find bar over the pages. Scanned pages keep the text that was read from them, so they're found too.
- **When a file opens.** If a document has resident or foreigner registration, card or passport numbers that aren't covered, Sealworks says how many it found and offers to cover them. You confirm each one, and you can turn this off in Find and cover.
- **iPad.** Sign here mode fills the whole screen, and turning the iPad no longer leaves the pages small and off to one side.

## What's new in 2.0

Sealworks 2.0 rebuilds the editor around four modes and one **Done** button. Your Library, signatures, stamps and saved forms carry over from 1.x as they are.

- **Four modes.** **Sign & stamp**, **Cover**, **Pages** and **Check** sit in a switch at the top of the window, or in a bar at the bottom of a narrow window. Each mode has one panel holding everything that belongs to it. The ⋮ menu, the tool strip and the bottom bar are gone.
- **Done saves in one press.** It opens the save window straight away, and it turns off when there's nothing new to save.
- **Find and cover reads scanned pages.** Scans and phone photos are read on your computer (Apple Vision on a Mac, PaddleOCR on Windows) and searched like any other page. Nothing is uploaded.
- **Trusted time, if you want it.** An opt-in time stamp from DigiCert (PAdES B-T) on each seal. Only a hash of the seal is sent.
- **Open PDFs in Sealworks.** After your first save, Sealworks offers once to become your default PDF app and shows how.
- **Drag to any page.** Hold a signature at the window's edge and the document scrolls under it.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/hero-dark-en.png">
  <img src="docs/images/hero-en.png" alt="Sealworks 2.0 on macOS: the mode switch Sign &amp; stamp, Cover, Pages and Check at the top, a residential lease signed on the tenant's line with the date and initials, and the Done button" width="900">
</picture>

The [release notes](https://github.com/falcons-eyes/pdf-editor/releases/latest) list every change.

## Who it's for

Sealworks is for you if signing one page of a contract means any of these:

- You print it, sign it with a pen, scan it again and send it back.
- Paying for Acrobat just to add a signature feels like too much.
- Getting a stamp image into macOS Preview or a PDF viewer is fiddly.
- You'd rather not upload company papers to a website you've never heard of.

<img src="docs/images/before-after-en.png" alt="Before: print, sign, scan, send. With Sealworks: open, place, press Done" width="900">

## Three steps

<img src="docs/images/steps-en.png" alt="1 Open a PDF, 2 Place your signature, 3 Press Done" width="900">

1. **Open a PDF.** Click `Open new PDF`, or drop a PDF onto the window.
2. **Place your signature.** In `Sign & stamp`, click a signature or stamp in the panel on the right, or drag it where it belongs. Drag a corner to resize it and the round handle on top to rotate it.
3. **Press `Done`.** Sealworks saves a new PDF next to the original, named like `Contract_signed.pdf`. Your original stays as it is. Turn on `Seal and save` in the save window if you want later edits to show.

## Four modes

The editor has four modes. The same four, with the same names and panels, are on the desktop and in a narrow window.

| Mode | What's in it |
| --- | --- |
| **Sign & stamp** | Your signatures and stamps (image, drawn, text and date). Fields for others to fill: signature, check and photo boxes. Sign here mode. Forms: save as form, Make many, and the forms you saved. |
| **Cover** | Draw a cover box by dragging on the page. Find and cover. Make a copy for one use. |
| **Pages** | Add pages from a PDF or from photos, reorder, rotate, delete, save some pages as their own file, put 2, 4 or 6 photos on a page. |
| **Check** | Before you send. The hidden text check. Verify seal, for any PDF you pick. |

A placed item has its own buttons: duplicate, center, put on every page at the same spot, move to page, seal across pages (간인) and remove. **Done** saves. Zoom stays on ⌘+ ⌘− ⌘0 (Ctrl on Windows) and in the title bar.

## Made for moments like these

The Library home has an example gallery: twenty-two everyday situations, each a ready-to-try document in English or Korean. Six of them, with the signatures and stamps already placed:

<table>
  <tr>
    <td width="50%"><img src="site/assets/uses/lease-en.webp" alt="A lease with the landlord's and tenant's signatures on the signing lines"><br><b>Your landlord emailed the lease.</b> Sign it and send it straight back without printing anything.</td>
    <td width="50%"><img src="site/assets/uses/parttime-en.webp" alt="An employment agreement signed by the employer and the employee"><br><b>A new part-timer starts today.</b> They sign the contract on the shop tablet, and you add your stamp.</td>
  </tr>
  <tr>
    <td><img src="site/assets/uses/quote-en.webp" alt="A quote with the company stamp in the Authorized by box"><br><b>The quote has to go out today.</b> Stamp your company seal from a photo, with the white paper removed.</td>
    <td><img src="site/assets/uses/school-en.webp" alt="A field trip form with ticked consent boxes and the parent's signature"><br><b>The school sent a field trip form.</b> Tick the boxes and sign it neatly instead of sending a phone photo.</td>
  </tr>
  <tr>
    <td><img src="site/assets/uses/expense-en.webp" alt="A leave request with initials in the Prepared box of the approval table"><br><b>Expense forms need your approval.</b> Put your stamp in the same spot on every page at once.</td>
    <td><img src="site/assets/uses/freelance-en.webp" alt="A services agreement with Party B's signature and company stamp"><br><b>You're sending a freelance contract.</b> Sign and seal it, and you'll know right away if anyone edits it later.</td>
  </tr>
</table>

## More than signatures

Sealworks also handles the paperwork around a signature. Each tool works for many kinds of documents, and the eight below are examples you can open from the Library's home screen. Click a picture to watch a short clip.

<table>
  <tr><td width="50%"><a href="docs/media/workflows/receipts-en.mp4"><img src="docs/media/workflows/receipts-en.webp" alt="An expense claim with four receipt photos on one A4 page"></a><br><b>Four receipts on one A4 page</b><br>The <b>Pages</b> mode puts 2, 4 or 6 photos on one page. You can also add pages from another PDF, reorder them, and save some pages as their own file.</td><td width="50%"><a href="docs/media/workflows/idcopy-en.mp4"><img src="docs/media/workflows/idcopy-en.webp" alt="A sample ID card with half its number covered and a “for the bank loan only” pattern across the page"></a><br><b>An ID copy with half the number covered</b><br>In <b>Cover</b>, drag a box over the number and save: that page becomes an image, so the text under the box is really gone. A “for this purpose only” pattern can run across the whole page.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/bundle-en.mp4"><img src="docs/media/workflows/bundle-en.webp" alt="Evidence documents combined into one file with page numbers and a certified copy stamp"></a><br><b>Evidence in one file, with page numbers</b><br>Combine several PDFs, then put page numbers like “Page 1 of 3” and a certified copy stamp on every page at once.</td><td width="50%"><a href="docs/media/workflows/certificates-en.mp4"><img src="docs/media/workflows/certificates-en.webp" alt="Certificates made from a list, one name each"></a><br><b>Five certificates, one name each</b><br>Save the layout as a <b>form</b>, paste a list, and get one PDF per row. You can paste straight from a spreadsheet, and seal each file as it’s made.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/consent-en.mp4"><img src="docs/media/workflows/consent-en.webp" alt="A treatment consent form a client filled in and signed in Sign here mode"></a><br><b>A consent form for each client on the shop tablet</b><br>In <b>Sign here mode</b>, each client types their name, ticks the boxes and signs, and gets a file of their own. The screen then clears for the next person.</td><td width="50%"><a href="docs/media/workflows/inspection-en.mp4"><img src="docs/media/workflows/inspection-en.webp" alt="A move-in condition report with room photos and both signatures"></a><br><b>The flat’s condition on move-in day, with photos</b><br>Add the room photos as pages, tick the boxes, and have the tenant and the landlord both sign. Seal it, and you’ll know later if anything was changed.</td></tr>
  <tr><td width="50%"><a href="docs/media/workflows/noai-en.mp4"><img src="docs/media/workflows/noai-en.webp" alt="Verify seal showing a No AI notice covered by the seal"></a><br><b>Mark a file as not for AI, then seal it</b><br>The <b>No AI notice</b> writes a machine-readable reservation into the file. If the file is sealed, removing the notice breaks the seal.</td><td width="50%"><a href="docs/media/workflows/aiguard-en.mp4"><img src="docs/media/workflows/aiguard-en.webp" alt="The hidden text check pointing out white text in a job application"></a><br><b>Check a file you got for hidden text</b><br>Sealworks finds text a person can’t see but an AI reads, like white or tiny text, and shows where it is and what it says.</td></tr>
</table>

### Before you send

These are the checks you'd make just before a document goes out. Four examples on the Library's home screen let you try them: a bank book copy, a support record, a payslip batch, and a quote with a contract.

- **Find and cover** (Cover mode): searches each page for resident registration numbers (or only their back half), foreigner registration numbers, phone numbers, email addresses, account numbers next to a bank's name, card numbers, passport numbers, business registration numbers and any words you type. Each match appears as a proposed cover box that you keep or leave out. Since 2.0, pages with no text, such as scans and photos, are read on your computer first and searched the same way.
- **Before you send** (Check mode, or from the save window): lists personal data that isn't covered, hidden text, empty fields, a missing 간인, comments other programs left, draft words, scans that weren't read yet, and file details such as the title and author. Some items have a button that fixes them, and you can remove the file details when you save. The check never stops you from saving.
- **Make a copy for one use** (Cover mode): choose an ID card, driver's license, bank book or business registration, and type who it's for. Sealworks puts "For {recipient} only, {date}, not for any other use" across every page and proposes what to cover. Type several recipients, one per line, to get one file for each. Box positions on photos are rough, and the app asks you to check them.
- **Read back after saving**: after Find and cover or a copy for one use, Sealworks reads the saved file back and tells you if a covered place is still in it as text, or if a number sits outside a box.

### When AI reads your documents

People now feed the PDFs they receive into AI tools. Sealworks does what it can about that and tells you plainly what it can't do.

- **Text-free copy**: every page is saved as an image, so tools that read a PDF's text get nothing. A vision model or OCR can still read the pixels, and screen readers can't read the copy.
- **No AI notice**: a machine-readable reservation from AI training and analysis (W3C TDMRep and IPTC PLUS) goes into the file's XMP metadata, with an optional line at the foot of each page. If you seal the file, the seal covers the notice, so `Verify seal` shows if someone removes it. The notice states your rights; it doesn't lock anything.
- **Hidden text check**: when you open a PDF or verify a seal, Sealworks looks for text a person can't see but a machine reads, such as invisible, white, tiny or off-page text, and tells you where it is. You can also run it from the Check mode.

Sealworks deliberately doesn't hide instructions for AI inside documents. Hidden instructions would attack the recipient's own tools, screen readers would read the hidden text aloud, and email security scanners flag such files as malicious.

## Seal: tamper-evident PDFs

<img src="docs/images/seal-en.gif" alt="Pressing Done on a signed settlement agreement and saving with Seal and save; Verify seal shows Seal intact, and the copy that came back edited shows Modified after sealing" width="900">

**What it does.** When you save with `Seal and save`, Sealworks adds a digital signature (PAdES) to the finished PDF. The seal covers every byte of the file. If anyone changes the file afterwards, even by one character, the seal no longer matches and the change shows. The seal can't stop anyone from editing a copy. It makes edits impossible to hide.

The first time you seal, Sealworks asks for your name (and, if you like, your organization). It then makes a sealer identity on your computer: a private key and a certificate with that name. The name goes into every file you seal.

<img src="docs/images/seal-states-en.png" alt="Three results of Verify seal: Seal intact, Modified after sealing, Not sealed" width="900">

**How to check a file in Sealworks.** In the editor, open the `Check` mode and click `Verify seal…`. On the Library screen, click `Verify seal` next to `Open new PDF`. Then drop the PDF on the dialog or click `Choose file…`. Checking a file never adds it to your Library. You'll see one of these:

| Result | What it means |
| --- | --- |
| **Seal intact** | Nothing in the file has changed since it was sealed. |
| **Modified after sealing** | The file was changed after sealing, for example re-saved in another app. Ask the sender for the file again. |
| **Seal is not valid** | The seal doesn't match the contents, or it's damaged. Don't rely on the file. |
| **Not sealed** | The PDF has no seal, so there's no way to tell whether it was changed. |

The result also shows who sealed it, when, and the certificate **fingerprint**. A seal with a trusted time also shows a **Trusted time** row.

**Trusted time (optional, new in 2.0).** Normally the sealing time comes from your computer's clock. Turn on `Add a trusted time` under `Sealer…` and each seal also gets a time stamp from DigiCert's time server (RFC 3161, PAdES B-T), so the time can be checked independently. Sealworks sends only the SHA-256 hash of the seal; your document and name are never sent. If the time server can't be reached, Sealworks asks whether to seal without the time. It's off by default, and while it's off Sealworks makes no network request.

**How to check a file in Adobe Acrobat.** Open the PDF in Acrobat or the free Acrobat Reader and open the Signatures panel. Acrobat shows whether the document was changed after it was signed. It will also say the signer's identity can't be verified. That's expected: the certificate was made by Sealworks on the sender's computer, not bought from a certificate authority.

**Checking who sealed it.** Because the certificate is self-made, the name in a seal only tells you what the sealer typed. To be sure a file came from a particular person, compare fingerprints. The sender finds theirs under `Sealer…` (it's also shown in `Verify seal`) and shares it with you once, for example by phone or in person. If the fingerprint in the file matches, the file was sealed with their key.

**Good to know**

- A seal shows tampering. It doesn't prevent it, and it can't stop someone from removing the seal and sending the file on as an ordinary, unsealed PDF. If a seal matters to you, check that one is there.
- Re-saving a sealed PDF in another app usually breaks the seal. macOS Preview can do this even when you only add a note or highlight. Keep the file exactly as you received it.
- The seal is meant for spotting changes. It isn't a certified electronic signature under any law. If a document needs a particular kind of electronic signature, check what the recipient or the law requires.
- **Back up your seal key.** Your sealer identity lives only on this computer. Use `Sealer…` › `Back up…` to save it as a password-protected `.p12` file. If you lose or reset the computer without a backup, you'll have to make a new identity, and its fingerprint will be different. `Import…` restores a backup, or brings in a `.p12` / `.pfx` certificate you already have.

## Features

<img src="docs/images/features-en.png" alt="Draw your signature, clean stamp photos, seal, text and date stamps, Library, English or Korean" width="900">

| | |
| --- | --- |
| **Four modes and Done** | Sign & stamp, Cover, Pages and Check, each with one panel. `Done` saves a new file in one press and turns off when there's nothing new to save. |
| **Draw your signature** | With a mouse or trackpad. Ink in black, blue or red, in three weights. |
| **Stamps and images** | Import a PNG or JPG, or paste one (⌘V / Ctrl+V). For a photo of a stamp on paper, Sealworks removes the white background. |
| **Text and date stamps** | Your name, today's date, “Approved”, “Copy” and more, in sans, handwriting or serif type. |
| **Get the placement right** | Size, rotation, opacity and ink color. Type a position in mm, or let the guides snap it into place. |
| **Many pages** | Copy a placed item to other pages, use `Put on every page at the same spot`, or drag it to any page: the document scrolls when you hold it at the window's edge. `Move to page…` keeps its spot on the page. |
| **Seal across pages (간인)** | Stamp across the edge between pages, as on Korean contracts. Each page gets its half, and the halves stay in the saved PDF. |
| **Check marks** | ✓, ✗ and ○ in the text stamp dialog, sized for the check boxes on a form. |
| **Example gallery** | Twenty-two everyday documents to try on the Library home, from a lease to a client consent form. [See above](#made-for-moments-like-these). |
| **Pages** | Add pages from another PDF or from photos, drag to reorder, rotate and delete. Save some pages as their own file, or put 2, 4 or 6 photos on one page. |
| **Cover boxes** | Pages with a cover box are rebuilt as images when you save, so what's under the box isn't in the new file. |
| **Find and cover** | Finds registration, phone, card and account numbers and proposes cover boxes, also on scanned pages, which are read on your device (macOS and Windows). When a file opens, it tells you about registration, card and passport numbers that aren't covered yet. |
| **Scan paper** | Turn a photo of a sheet of paper into a straight page: the document camera on an iPhone or iPad, Continuity Camera in Sealworks Native on a Mac, or a photo you open on Windows or a Mac. |
| **Find in document** | ⌘F / Ctrl+F finds words on every page, including pages you scanned in Sealworks. |
| **Before you send** | Shows uncovered personal data, empty fields, leftover comments, unread scans and file details in one list before you save. |
| **Copy for one use** | Puts a "For {recipient} only, {date}" line across an ID or bank book copy and makes a separate file for each recipient. |
| **Patterns and certified copies** | Tile a line like "For the bank only" across the page, and stamp a certified copy stamp. |
| **Fields that fill themselves** | Put `{page} of {pages}`, `{date}`, `{name}` and other fields in a text stamp, and Sealworks fills them per page or per person. |
| **Forms and Make many** | Save a layout as a form, then make one PDF per row of a list, or put the same items on several PDFs at once. |
| **Sign here mode** | A full-screen tablet mode that takes one person's signature at a time and saves a new file for each. Leaving takes a long press and a staff PIN. |
| **AI reading** | Text-free copies, a No AI notice that the seal covers, and a hidden text check for files you receive. [More above](#when-ai-reads-your-documents). |
| **People I trust and the seal log** | Save the seals of people you hear from often under a name, and export a log of your sealed saves as CSV. A company stamp can be set to log every use. |
| **Add once, reuse** | Signatures and stamps you add stay in the list, ready for the next document. |
| **Seal and save** | A tamper-evident digital signature, so any later edit shows, with an optional trusted time. [More above](#seal-tamper-evident-pdfs). |
| **Default PDF app** | After your first save, Sealworks offers once to open your PDFs from now on, with the steps for macOS and Windows. It's in the menu too. |
| **Library saves as you go** | Documents you open and the signatures you place are saved in the app automatically, so you can come back later. Each document shows whether it was saved as a file or needs a look. |
| **Tells you when files change** | If the original or the file you saved is moved, renamed or edited in Finder or File Explorer, Sealworks tells you. You can reconnect a moved original. |
| **Undo** | ⌘Z / Ctrl+Z takes back a mistake. |
| **English or Korean** | Switch any time. [See below](#language). |
| **Stays on your computer** | Works offline, with no upload, no account and no usage tracking. Scanned pages are read on your device. The opt-in trusted time sends only the seal's hash. |

## Screenshots

macOS, in light and dark. The Windows app has the same layout, with the window buttons on the right.

<table>
  <tr>
    <td><img src="docs/images/hero-en.png" alt="Sealworks 2.0 in light mode: a residential lease with the tenant’s signature, the date and initials on every page"></td>
    <td><img src="docs/images/hero-dark-en.png" alt="The same lease in Sealworks 2.0 in dark mode"></td>
  </tr>
</table>

### Mac, iPhone and iPad

The native apps run the same editor inside each system's own windows, toolbars and sheets. These were taken with the example documents that come with the app.

**Mac (Sealworks Native)**

<table>
  <tr>
    <td width="50%"><img src="site/assets/native/mac-lease-en.webp" alt="A lease with both signatures placed, the tenant's signature selected and its size, rotation and ink color in the inspector"><br>Sign a lease, then fine-tune the selected signature in the inspector.</td>
    <td width="50%"><img src="site/assets/native/mac-idcopy-en.webp" alt="A sample ID card copy with the number covered and a one-use pattern across the page"><br>Send an ID copy for one use: the number covered, a pattern saying who it's for.</td>
  </tr>
  <tr>
    <td><img src="site/assets/native/mac-receipts-en.webp" alt="The Pages sheet over an expense claim, with a page of four receipt photos"><br>Add receipt photos as pages, four to a page.</td>
    <td><img src="site/assets/native/mac-aiguard-en.webp" alt="The hidden text check listing white text written for AI tools on a job application"><br>The hidden text check finds white text written for AI tools.</td>
  </tr>
</table>

**iPhone**

<table>
  <tr>
    <td width="33%"><img src="site/assets/native/iphone-parttime-en.webp" alt="A signed part-time employment agreement on an iPhone"><br>Sign a job offer where it arrived.</td>
    <td width="33%"><img src="site/assets/native/iphone-school-en.webp" alt="A field trip permission slip on an iPhone with boxes ticked and the parent's signature"><br>Tick and sign a school form.</td>
    <td width="33%"><img src="site/assets/native/iphone-idcopy-en.webp" alt="An ID card copy on an iPhone with the number covered"><br>Cover your ID number before sending.</td>
  </tr>
</table>

**iPad**

<table>
  <tr>
    <td width="33%"><img src="site/assets/native/ipad-freelance-en.webp" alt="A signed and stamped contract on an iPad in landscape, with page thumbnails and tools beside it"><br>Sign and stamp a contract.</td>
    <td width="33%"><img src="site/assets/native/ipad-inspection-en.webp" alt="A move-in condition report on an iPad with ticks, notes and both signatures"><br>Fill in a move-in report on the spot.</td>
    <td width="33%"><img src="site/assets/native/ipad-receipts-en.webp" alt="The Pages sheet on an iPad with an expense claim and receipt photos"><br>Put receipt photos in order.</td>
  </tr>
</table>

## Download

[**Get the latest version →**](https://github.com/falcons-eyes/pdf-editor/releases/latest)

| Your computer | File to download |
| --- | --- |
| Mac with Apple silicon (M1, M2, M3, M4…), macOS 13 or later | `Sealworks-2.1.0-arm64.dmg` |
| Mac with an Intel processor, macOS 13 or later | `Sealworks-2.1.0-x64.dmg` |
| Windows 10 or 11 (64-bit) | `Sealworks-2.1.0-setup-x64.exe` (installer) |
| Windows, without installing | `Sealworks-2.1.0-portable-x64.exe` (runs as is) |
| Mac, the new native app, macOS 26 or later (Apple silicon and Intel) | `Sealworks-2.1.0-macOS-native.dmg` |
| iPhone or iPad, iOS or iPadOS 26 or later, through a sideloading tool | `Sealworks-2.1.0-iOS-unsigned.ipa` |

[Google Play](https://play.google.com/store/apps/details?id=com.falconoon.sealworks) (Android 8 or later): available now, version 2.0, with the same features as the desktop app except the trusted time (the Android app has no internet permission). Mac App Store and Microsoft Store: coming soon. Store versions install and update like any other app.

> Not sure which Mac you have? Choose Apple menu › **About This Mac**. If it says `Chip  Apple M…`, you have Apple silicon. If it says `Processor  … Intel …`, you have an Intel Mac.

The native Mac app, **Sealworks Native**, is new in 2.0.1. It installs next to the Mac app above and keeps a Library of its own, so it doesn't list the documents you opened in the other one. The iPhone and iPad file is unsigned: it installs only through a sideloading tool, which signs it with your own Apple Account.

Updating from 1.x: install 2.0 over it. Your Library, signatures, stamps, forms and seal key stay where they are.

## First launch

The DMG and EXE downloads aren't signed with paid Apple or Microsoft certificates, so macOS and Windows warn you the first time. Allow it once and it opens normally after that.

### macOS

1. Open the DMG and drag **Sealworks** to the `Applications` folder.
2. Open Sealworks from `Applications`. macOS says **“Sealworks” Not Opened** because Apple could not check it for malware. Click **Done**. Don't click **Move to Trash**: that throws the app away. (If you did, drag Sealworks from the Trash back to `Applications`.)
3. Open **System Settings › Privacy & Security** and scroll down to **Security**. Next to “Sealworks.app” was blocked to protect your Mac, click **Open Anyway**.

   <img src="docs/images/macos-open-anyway.png" alt="System Settings, Privacy & Security: under Security, the message “Sealworks.app” was blocked to protect your Mac, with the Open Anyway button next to it" width="727">

4. Click **Open Anyway** again in the window that asks, and confirm with your password or Touch ID. Sealworks opens, and from then on it opens normally like any other app.

On macOS 14 Sonoma or earlier, you can also **right-click (Control-click) Sealworks › Open** in Finder › Applications.

<details>
<summary>If it says the app “is damaged and can't be opened”</summary>

That comes from the quarantine flag macOS puts on downloaded files. Paste this into Terminal, press Return, and open the app again.

```sh
xattr -dr com.apple.quarantine "/Applications/Sealworks.app"
```

</details>

### Windows

1. Run the `…-setup-x64.exe` you downloaded.
2. If a blue “Windows protected your PC” box appears, click **More info**, then **Run anyway**.
3. When setup finishes, open **Sealworks** from the Start menu. You can also right-click a PDF › Open with › Sealworks, or let Sealworks set itself up as the default PDF app after your first save.

## Privacy and your data

- Your PDFs and images are processed **only on this computer**. Sealworks doesn't send them anywhere and doesn't use the network. Scanned pages are read by OCR on your device. With “Add a trusted time” turned on in the Sealer, sealing sends only the signature's hash (32 bytes) to DigiCert's time server. Your document and name are never sent.
- Sealworks **never changes your original PDF**. It works on a copy in the Library and writes a new PDF only when you press `Done` and save.
- The Library (document copies, where you placed signatures, your signatures and stamps, saved forms, the seal log, People I trust, settings) is kept in this folder:

| System | Folder |
| --- | --- |
| macOS | `~/Library/Application Support/PDF Editor` |
| Windows | `%APPDATA%\PDF Editor` |

The folder keeps its old name from when the app was called PDF Editor, so updating from 1.0 keeps all your documents. To erase the Library completely, quit Sealworks and delete this folder. Uninstalling the app leaves the folder in place.

- On Android, the Library stays in the app's private storage, which other apps can't read, and uninstalling the app removes it.
- Your seal key is stored in that folder's `seal` subfolder, encrypted with a key that macOS Keychain, Windows (DPAPI) or the Android Keystore protects. It never leaves your device. Your name, the certificate fingerprint and the time do go into each PDF you seal, so anyone you send it to can see them.

Read the full [privacy policy](PRIVACY.md) and the [terms of use](https://sealworks.falconoon.com/terms/).

## Language

Sealworks speaks English and Korean. The first time it opens, it follows your computer's language. To switch, click `English` or `한국어` at the bottom right of the window (in the status bar), or use **View › Language**. Everything switches in place: nothing reloads, and your work stays where it is. Sealworks remembers your choice.

## Build from source

You need [Node.js](https://nodejs.org/) LTS.

```sh
cd desktop
npm ci
npm start           # run it for development
npm run dist:mac    # DMG files (Apple silicon, Intel) in desktop/dist/
npm run dist:win    # installer and portable EXE in desktop/dist/
```

See [desktop/README.md](desktop/README.md) for details, including how the OCR engine (`rust/crates/sw-ocr`) is built into the app.

The Android app is a small Capacitor shell around the same page. You need JDK 21 (Android Studio's bundled one works) and the Android SDK:

```sh
cd mobile
npm ci
npm run apk         # debug APK in mobile/android/app/build/outputs/apk/debug/
```

See [mobile/README.md](mobile/README.md) for details.

- The whole interface is one file, [web/pdf-editor.html](web/pdf-editor.html). You can preview it in a browser with `python3 web/dev_server.py`.
- The README images and the website's screenshots and clips are made from the real interface with [docs/tools/render.sh](docs/tools/render.sh), in both languages, using made-up documents only.
- The old Python (Tkinter) prototype has been removed. It is still in the git history up to v1.1.0.

## License

Sealworks is **source-available**: you can read all of its code here, but it is not open source. The source code is licensed under the [PolyForm Strict License 1.0.0](LICENSE), with [additional permissions](LICENSE-PERMISSIONS.md) for the official app.

Copyright (c) 2026 Falcon Eyes Inc. (주식회사 팔콘아이즈). Sealworks — https://sealworks.falconoon.com

What that means, in short (the [LICENSE](LICENSE) and [LICENSE-PERMISSIONS.md](LICENSE-PERMISSIONS.md) texts are what count):

- **The official app is free for everyone, for any purpose.** Anyone, including businesses, may install and use the official, unmodified Sealworks app from GitHub Releases, the Mac App Store, the Microsoft Store or Google Play, including for work such as signing contracts.
- **You can share the official app.** Pass on exact, unmodified copies of the official app files free of charge, together with the license and with the Sealworks name and icon unchanged.
- **The source code is for noncommercial use only.** Personal study, hobby projects, research and experiments, and use by charities, schools, public research bodies, public safety or health organizations, environmental organizations and government institutions.
- **Not allowed without a separate license:** changing Sealworks or making new works based on it (including repackaged or rebranded builds), sharing the source code or changed copies, charging for copies, commercial use of the source code, or using the Sealworks name and icon beyond [TRADEMARKS.md](TRADEMARKS.md). See [COMMERCIAL.md](COMMERCIAL.md) or write to support@falconoon.com.
- **Contributing:** issues and pull requests are welcome. See [CONTRIBUTING.md](CONTRIBUTING.md). Found a security problem? See [SECURITY.md](SECURITY.md).

**Earlier versions were MIT.** Sealworks versions up to and including v1.1.0, and everything published in this repository before the license changed, were released under the MIT License. If you got a copy under MIT, that copy keeps its MIT terms. Starting with the first release after v1.1.0, Sealworks is licensed under PolyForm Strict 1.0.0 with the additional permissions above. The MIT License covers copyright only. It never gave anyone the right to use the Sealworks name or icon.

Sealworks uses these open-source components. They keep their own licenses, listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md):

- [PDF.js](https://github.com/mozilla/pdf.js) (Apache-2.0)
- [pdf-lib](https://github.com/Hopding/pdf-lib) (MIT)
- [Electron](https://www.electronjs.org/) (MIT)
- [node-forge](https://github.com/digitalbazaar/forge) (used under the BSD-3-Clause license)
- [@signpdf](https://github.com/vbuch/node-signpdf) (MIT)
- [PaddleOCR](https://github.com/PaddlePaddle/PaddleOCR) PP-OCRv5 models (Apache-2.0) and [tract](https://github.com/sonos/tract) (MIT or Apache-2.0), for reading scanned pages on Windows and Android
- Fonts: IBM Plex Sans KR, IBM Plex Mono, Nanum Myeongjo, Nanum Pen Script (SIL Open Font License 1.1)

Privacy: [PRIVACY.md](PRIVACY.md) · Questions and bug reports: [GitHub Issues](https://github.com/falcons-eyes/pdf-editor/issues)
