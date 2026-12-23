# erp-client test fixtures

## `real_login_structure.html`

Sanitized reconstruction of the MITAOE MasterSoft ERP login page
**structure**, from the live capture of 23 Dec 2026. It exists so
login-form discovery (`src/login.rs`) can be tested against the
real field names and form shape without any real session material.

### Sanitization — what is dummy

- Form action `./DUMMY_ENC_SEGMENT?%2f` — the real action is
  `./<enc>?%2f` with a per-session encrypted segment. Never put a
  real segment here.
- `__VIEWSTATE`, `__VIEWSTATEGENERATOR`, `__EVENTVALIDATION` carry
  `DUMMY_*` values; all other hidden fields are empty / `0`.
- `imgCaptcha` is a 1×1 transparent PNG data URI, not a real captcha.
- The modal captcha `CaptchaImage.axd?guid=DUMMY_GUID` has a dummy guid.
- No username, password, OTP, or account value anywhere
  (`hdnusername` / `hdnpassword` are empty, as on a fresh page).

**Never replace this file with a raw captured page.** If the ERP
login page changes, re-capture, re-sanitize the same way, and update
the inventory below.

### Reconstructed (not in the capture summary)

The capture summary named the fields but not every attribute, so
these are plausible stand-ins, marked in the HTML comments too:

- The three watermark client-state ids
  (`<field>_TextBoxWatermarkExtender_ClientState` pattern).
- Logo / background / QR image ids and `src` paths.
- The modal captcha image id (`imgForgotCaptcha`) and the
  forgot-password trigger anchor.
- Placeholders, labels, and the `__doPostBack` script stub.

Everything else — form id/method/action shape, every field name,
`maxlength="4"` on `txtcaptcha`, the anchor `btnLogin`, the modal
submit buttons, the inlined data-URI captcha vs the modal's
`CaptchaImage.axd` image, and the 28 hidden field names — is as
captured.

### Inventory (as captured)

- One form: `Form1`, `method="post"`, action `./<enc>?%2f`.
  The forgot-password modal is **inside** the same form.
- Login: `txt_username` (text), `txt_password` (password),
  `imgCaptcha` (data-URI PNG), `txtcaptcha` (text, maxlength 4),
  `chkRemember` (checkbox), `btnLogin` (**anchor**,
  `javascript:__doPostBack('btnLogin','')` — not a submit input).
- Forgot modal: `txtName`, `txt_emailid`, `CaptchaImage.axd` image,
  `txt_captcha`, and submits `btn_Reset` / `btnCancel` — the only
  real submit inputs on the page.
- 28 hidden fields: `Script_water_HiddenField`, `__EVENTTARGET`,
  `__EVENTARGUMENT`, `__VIEWSTATE`, `__VIEWSTATEGENERATOR`,
  `__VIEWSTATEENCRYPTED`, `__EVENTVALIDATION`, `hdnFontColor`,
  3× watermark client states, `hdnSystemCaptcha`, `hdfuserno`,
  `hdffirstlog`, `hdflastlogout`, `hdfAllowpopup`, `hdnusername`,
  `hdnpassword`, `hdnverifyotpmins`, `hdnsendotpmin`,
  `hdnstoreverifymin`, `hdnemailotp`, `hdnmobotp`, `hdnotpattemps`,
  `hdnotpmins`, `hdnstoredattemps`, `hdnemailattempts`,
  `hdnmobileattempts`. (Spellings exactly as captured, including
  `hdnotpattemps` / `hdnstoredattemps`.)

### Parser implications this fixture pins down

1. **No login submit pair.** A browser login POST carries
   `__EVENTTARGET=btnLogin` (set by `__doPostBack`), not a
   `btnLogin=...` submit value. Discovery that takes the first
   named submit input will pick `btn_Reset` from the modal — wrong.
2. **Captcha image is not fetchable.** `imgCaptcha` is a
   `data:image/png;base64,...` URI; the bytes must be decoded from
   the page, not GET-ed. Origin-pinning URL resolution rejects
   `data:` URIs, so this needs explicit handling, not a fetch.
3. **Two captcha text fields.** `txtcaptcha` (login) and
   `txt_captcha` (modal) both match a "captcha" hint; document
   order (login block first) is what disambiguates them. Likewise
   `txt_emailid` matches an "email" identifier hint — the real
   identifier `txt_username` comes first and matches "user".
4. **Modal fields ride along.** Every postback submits the modal
   fields (empty) too, plus all 28 hidden fields verbatim.

### Use

```rust
const LOGIN: &str = include_str!("fixtures/real_login_structure.html");
```

(from a test file in `tests/`). Pair it with a page URL on the ERP
origin whose directory makes `./DUMMY_ENC_SEGMENT?%2f` resolve the
way the real action does.
