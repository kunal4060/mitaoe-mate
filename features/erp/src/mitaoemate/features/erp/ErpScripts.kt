package mitaoemate.features.erp

/**
 * Scripts injected into the ERP WebView (none read cookies or form fields).
 *
 * [BRIDGE], [ACTIVITY], and [preferences] run at page start, first paint, and finish and are
 * idempotent. [ACTIVITY] and [PAGES] also refuse the ERP payment pages (see
 * ErpPaymentGuard.kt): payment is permanently out of the app, so its menu items are neither
 * listed nor clickable, and a Pay Now action or a form posting off ERP is stopped in the page.
 * They refuse write actions the same way while submit is disabled (ErpWriteGuard.kt):
 * write menu items are neither listed nor clickable, a form POST (login excepted), a
 * write-shaped or file-carrying request and the file chooser are stopped in the page,
 * and read pages/XHR pass untouched. Payment is judged first, as natively.
 * Their origin checks are only defence in depth: the enforcement is native — Android
 * injects the bridge object into [ORIGIN] frames only and drops non-main-frame messages, iOS
 * checks the message's frame and security origin — so a cross-origin frame (ERP's CAPTCHA, say)
 * or a page the main frame was redirected to cannot drive the app by calling the bridge directly.
 */
@Suppress("LargeClass") // Injected JS string constants only; splitting scatters one audited script set.
internal object ErpScripts {
    const val ORIGIN = "https://mitaoe.mastersofterp.in"

    /**
     * Cyrillic/Greek/small-cap look-alikes NFKD leaves ("P\u0430y" with a Cyrillic
     * \u0430, "\u1d18\u1d00\u028f" in small caps): folded to the ASCII they read as, mirroring
     * the native guard's fold, or the same pay label is refused by search and
     * clickable in the page. Interpolated into ACTIVITY, PAGES and waitForMenu.
     */
    private const val MATE_FOLD_JS = """
  const mateFoldMap = {
    '\u0430':'a','\u0435':'e','\u043e':'o','\u0440':'p','\u0441':'c','\u0443':'y','\u0445':'x',
    '\u043a':'k','\u043c':'m','\u043d':'h','\u0442':'t','\u0432':'b','\u0456':'i','\u0458':'j',
    '\u0455':'s','\u04bb':'h','\u0501':'d','\u051d':'w',
    '\u0410':'a','\u0412':'b','\u0415':'e','\u041a':'k','\u041c':'m','\u041d':'h','\u041e':'o',
    '\u0420':'p','\u0421':'c','\u0422':'t','\u0425':'x','\u0406':'i','\u0408':'j','\u0405':'s','\u04ba':'h',
    '\u03b1':'a','\u03b5':'e','\u03b7':'n','\u03b9':'i','\u03ba':'k','\u03bc':'m','\u03bd':'v',
    '\u03bf':'o','\u03c1':'p','\u03c4':'t','\u03c5':'u','\u03c7':'x','\u03c9':'w',
    '\u0391':'a','\u0392':'b','\u0395':'e','\u0397':'h','\u0399':'i','\u039a':'k','\u039c':'m',
    '\u039d':'n','\u039f':'o','\u03a1':'p','\u03a4':'t','\u03a7':'x','\u0396':'z',
    '\u1d00':'a','\u1d03':'b','\u1d04':'c','\u1d05':'d','\u1d07':'e','\ua730':'f','\u0262':'g',
    '\u029c':'h','\u026a':'i','\u1d0a':'j','\u1d0b':'k','\u029f':'l','\u1d0d':'m','\u0274':'n',
    '\u1d0f':'o','\u1d18':'p','\u0280':'r','\ua731':'s','\u1d1b':'t','\u1d1c':'u','\u1d20':'v',
    '\u1d21':'w','\u028f':'y','\u1d22':'z',
    '\u0251':'a','\u0261':'g','\u0131':'i','\u0142':'l','\u00f8':'o','\u0111':'d','\u0127':'h',
    '\u0167':'t','\u212f':'e','\u210e':'h','\u2134':'o'
  };
  const mateFold = text => (text || '').replace(
    /[\u00f8\u0111\u0127\u0131\u0142\u0167\u0250-\u02ff\u0391-\u03c9\u0400-\u04ff\u0500-\u052f\u1d00-\u1d2b\u210e\u212f\u2134\ua730-\ua731]/g,
    ch => mateFoldMap[ch] || ch);
"""


    /**
     * The write-action refusal shared by ACTIVITY, PAGES and waitForMenu,
     * mirroring ErpWriteGuard.kt (isWriteErpTitle/isWriteLikeErpUrl) the way
     * the payment copies mirror ErpPaymentGuard.kt — one shared copy here,
     * so the three scripts cannot drift apart. Needs mateFold (MATE_FOLD_JS)
     * defined before it. While submit is disabled the ERP browser must not
     * be a bypass around the hub's disabled actions.
     */
    private const val MATE_WRITE_JS = """
  const mateWriteLabels = new Set(['odapplybystudent', 'hostelleaveapply',
    'feedbacksubmission', 'studentcoursefeedback', 'grievanceredressal',
    'applyforbonafidecertificate', 'documentupload', 'assignmentupload',
    'applyforscholarship', 'scholarshipregistration', 'applyforbranchchange',
    'studentelectiveregistration', 'studentcourseregistration',
    'improvementexamregistration', 'examregistration']);
  const mateWriteNorm = text =>
    mateFold(text || '').normalize('NFKD').replace(/[^a-z0-9]/gi, '').toLowerCase();
  const mateWriteWords = text => mateFold(text || '').normalize('NFKD')
    .replace(/[\u0300-\u036f]/g, '').replace(/([a-z])([A-Z])/g, '$1 $2')
    .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
    .replace(/([a-zA-Z])([0-9])/g, '$1 $2')
    .replace(/([0-9])([a-zA-Z])/g, '$1 $2')
    .split(/[^a-z0-9]+/i).map(word => word.toLowerCase()).filter(Boolean);
  // Mirrors isWriteErpTitle: the catalog labels, apply/upload/feedback-
  // submission/registration/grievance-filing shapes and submit/save verbs.
  // Information about the same topic ("OD Status", "Course Registered",
  // "Uploaded Documents", "Submission Status") stays clickable.
  const mateIsWriteLabel = text => {
    const label = mateWriteNorm(text);
    if (!label) return false;
    if (mateWriteLabels.has(label)) return true;
    const words = mateWriteWords(text);
    if (words[0] === 'apply' || words[words.length - 1] === 'apply') return true;
    if (label.startsWith('applyfor') || label.endsWith('apply')) return true;
    if (words.includes('upload')) return true;
    if (label.includes('upload') && !label.includes('uploaded')) return true;
    if (words.includes('feedback') &&
        (words.includes('submission') || words.includes('submit'))) return true;
    if (label.includes('feedbacksubmission') || label.includes('feedbacksubmit') ||
        label.includes('submitfeedback')) return true;
    if (words[words.length - 1] === 'registration' || words[0] === 'register') return true;
    if (label.endsWith('registration') && !label.endsWith('registrationstatus') &&
        !label.endsWith('registrationdetails')) return true;
    if (words.includes('grievance') && words.some(word =>
        ['redressal', 'submission', 'submit', 'apply', 'new', 'create', 'file']
          .includes(word))) return true;
    if (words.includes('submit')) return true;
    if (words.includes('submission') && !words.some(word =>
        ['status', 'details', 'history', 'list', 'view'].includes(word))) return true;
    return ['save', 'update', 'delete', 'create'].includes(words[0]);
  };
  // Every name an element carries, as the payment check judges them.
  const mateHasWriteLabel = el => !!el && [
    el.textContent, el.value, el.getAttribute && el.getAttribute('aria-label'),
    el.getAttribute && el.getAttribute('title'), el.getAttribute && el.getAttribute('alt'),
    ...((el.getAttribute && el.getAttribute('aria-labelledby')) || '')
      .split(/\s+/).filter(Boolean)
      .map(id => document.getElementById(id)?.textContent || ''),
    ...(el.querySelectorAll ? Array.from(el.querySelectorAll('img[alt], [aria-label]'))
      .flatMap(node => [node.getAttribute('alt'), node.getAttribute('aria-label')]) : [])
  ].some(mateIsWriteLabel);
  const mateWriteAttr = value =>
    mateIsWriteLabel((value || '').replace(/'[^']*'|"[^"]*"/g, ''));
  const mateWriteHandler = el => mateWriteAttr(el?.getAttribute?.('onclick'));
  const mateWriteDecode = value => {
    let out = value;
    for (let i = 0; i < 3; i++) {
      const next = out.replace(/%([0-9a-f]{2})/gi, (match, hex) => {
        const code = parseInt(hex, 16);
        return code >= 0x20 && code <= 0x7e ? String.fromCharCode(code) : match;
      });
      if (next === out) break;
      out = next;
    }
    return out;
  };
  const mateWriteTokens = ['odapply', 'applyod', 'leaveapply', 'applyleave',
    'hostelleaveapply', 'feedbacksubmission', 'feedbacksubmit', 'submitfeedback',
    'grievanceredressal', 'grievancesubmit', 'submitgrievance', 'documentupload',
    'assignmentupload', 'uploaddocument', 'uploadassignment', 'bonafideapply',
    'applybonafide', 'scholarshipapply', 'applyscholarship',
    'scholarshipregistration', 'branchchangeapply', 'applybranchchange',
    'electiveregistration', 'courseregistration', 'examregistration',
    'improvementexamregistration'];
  // One plain route segment, mirroring native isWriteRouteSegment: ERP's
  // session-encrypted segment is a mixed token that can contain a short
  // verb by chance, so only letter-only route words are verb-judged.
  const mateWriteSegment = segment => {
    if (!segment || segment.length > 48 || !/^[A-Za-z._-]+$/.test(segment)) return false;
    const text = mateWriteNorm(segment);
    if (mateWriteTokens.some(token => text.includes(token))) return true;
    if (text.includes('apply') && !text.includes('applied')) return true;
    if (text.includes('upload') && !text.includes('uploaded')) return true;
    const words = mateWriteWords(segment);
    const verbs = ['submit', 'save', 'update', 'delete', 'insert', 'create'];
    if (verbs.includes(words[0]) || verbs.includes(words[words.length - 1])) return true;
    return text.includes('registration') &&
      !text.includes('registrationdetails') && !text.includes('registrationstatus') &&
      !text.includes('registrationlist') && !text.includes('registrationview') &&
      !text.includes('registrationhistory') && !text.includes('registrationreport');
  };
  // Mirrors isWriteLikeErpUrl: same-origin only (an external apply page is
  // the browser's, judged by its label), the login route never write-shaped,
  // the tail segment-scanned only.
  const mateWriteUrl = url => {
    if (url.origin !== location.origin) return false;
    if (url.pathname === '/erp/login' || url.pathname.startsWith('/erp/login/')) return false;
    const segments = mateWriteDecode(url.pathname).split('/').filter(Boolean);
    if (segments.some(mateWriteSegment)) return true;
    const squashed = mateWriteNorm(segments.join(''));
    if (mateWriteTokens.some(token => squashed.includes(token))) return true;
    const tail = mateWriteDecode(url.search + url.hash);
    return tail.split(/[^A-Za-z0-9._-]+/).filter(Boolean).some(mateWriteSegment);
  };
  const mateWriteRoute = value => {
    if (!value || value.startsWith('#')) return false;
    try { return mateWriteUrl(new URL(value, document.baseURI)); } catch (_) { return false; }
  };
  const mateWriteRequest = input => {
    try {
      return mateWriteUrl(new URL(input instanceof Request ? input.url : input,
        document.baseURI));
    } catch (_) { return false; }
  };
  // A file in the body is an upload whatever route it posts to.
  const mateBodyHasFile = body => {
    try {
      if (typeof File !== 'undefined' && body instanceof File) return true;
      if (typeof FormData !== 'undefined' && body instanceof FormData) {
        for (const value of body.values()) {
          if (typeof File !== 'undefined' && value instanceof File) return true;
        }
      }
    } catch (_) {}
    return false;
  };
"""

    /** Exposes the JS bridge shim (`callHandler`) over `window.mitaoemate.call`. */
    const val BRIDGE = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in' || !window.mitaoemate) return;
  // Always (re)install ours, even when an object already claims __mateBridge:
  // a page script that ran before injection (Android injects at page start,
  // not document start) could plant exactly that claim on a fake bridge that
  // swallows the payment-blocked and menu messages, and an early return on
  // the claim would keep the fake. Reinstalling over our own locked bridge
  // simply fails in the catches below and leaves the genuine one in place.
  // Locking the property stops a later script replacing it.
  // Captured, not read back at call time: a later page script overwriting
  // window.mitaoemate must not be able to swallow the messages below. The
  // origin-restricted object's postMessage is bound once, here, for the
  // same reason; iOS's handler shim has no postMessage and falls to call.
  const nativeBridge = window.mitaoemate;
  const nativePostMessage = typeof window.mitaoemate.postMessage === 'function'
    ? window.mitaoemate.postMessage.bind(nativeBridge) : null;
  const bridge = {
    __mateBridge: true,
    callHandler: function(name) {
      try {
        const args = Array.prototype.slice.call(arguments, 1);
        // Android's origin-restricted message object, or iOS's handler shim.
        if (nativePostMessage) {
          nativePostMessage(JSON.stringify([name].concat(args)));
        } else {
          nativeBridge.call(name, JSON.stringify(args));
        }
      } catch (_) {}
      return Promise.resolve();
    }
  };
  try {
    Object.defineProperty(window, 'flutter_inappwebview',
      {value: bridge, writable: false, configurable: false});
  } catch (_) {
    try { window.flutter_inappwebview = bridge; } catch (_) {}
  }
})();
"""

    /** Reports whether any inner element is scrolled down so pull-to-refresh only starts at the top. */
    const val SCROLL = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in' || window.__mateScroll) return;
  window.__mateScroll = true;
  const scrolled = new Set();
  function report(wasTop) {
    // A bridge object a page script planted first may throw; scrolling must not.
    if (wasTop !== (scrolled.size === 0)) {
      try { window.flutter_inappwebview?.callHandler('erpScroll', scrolled.size === 0); } catch (_) {}
    }
  }
  function prune() {
    const wasTop = scrolled.size === 0;
    scrolled.forEach(function(el) { if (!el.isConnected || !(el.scrollTop > 0)) scrolled.delete(el); });
    report(wasTop);
  }
  document.addEventListener('scroll', function(e) {
    const target = e.target === document ? document.scrollingElement : e.target;
    if (!target) return;
    const wasTop = scrolled.size === 0;
    if (target.scrollTop > 0) scrolled.add(target); else scrolled.delete(target);
    scrolled.forEach(function(el) { if (!el.isConnected) scrolled.delete(el); });
    report(wasTop);
  }, {capture: true, passive: true});
  // ERP swaps its content in place: a scrolled panel that is removed without another
  // scroll event would otherwise leave pull-to-refresh disabled for the rest of the page.
  if (document.documentElement) {
    new MutationObserver(function() { if (scrolled.size) prune(); })
      .observe(document.documentElement, {childList: true, subtree: true});
  }
  // A page restored mid-scroll reports that at once, not on its first scroll event.
  if (document.scrollingElement && document.scrollingElement.scrollTop > 0) {
    scrolled.add(document.scrollingElement);
    try { window.flutter_inappwebview?.callHandler('erpScroll', false); } catch (_) {}
  }
})();
"""

    const val AUTHENTICATED =
        "location.origin === 'https://mitaoe.mastersofterp.in' && location.pathname !== '/erp/login' && !location.pathname.startsWith('/erp/login/') && !!document.querySelector('a[data-url]')"

    fun preferences(dark: Boolean, compact: Boolean, desktop: Boolean) = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return;
  // A toggle made while the page is still loading supersedes the DOMContentLoaded
  // re-apply of every earlier call, which would otherwise restore the stale values.
  const generation = (window.__matePrefsGeneration || 0) + 1;
  window.__matePrefsGeneration = generation;
  function apply() {
    if (!document.documentElement || window.__matePrefsGeneration !== generation) return;
    ${if (dark) DARK_MODE else REMOVE_DARK_MODE}
    ${if (compact) compactSpacing(1) else RESET_SPACING}
    ${if (desktop) DESKTOP_MODE else RESET_DESKTOP_MODE}
    ${if (compact) KEEP_HEADER_SPACE else ""}
  }
  apply();
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', apply, {once: true});
  }
})();
"""

    /** Observes XHR/fetch activity and login redirects without altering arguments, results, or errors. */
    // Not const: interpolates MATE_FOLD_JS.
    val ACTIVITY = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in' || window.__mateActivity) return;
  const id = String(performance.timeOrigin);
  window.__mateActivity = id;
  // Payment is permanently out of the app (fees read-only, no gateway, no hand-off): the ERP
  // payment menu items and any Pay Now action are refused here, in the capture phase before
  // ERP's own handlers run, and native code refuses them again if a click slips through.
  // Labels are normalised as Rust's EXCLUDED_MENU_LABELS check normalises them (ASCII
  // alphanumerics, lower-cased); keep this set in sync with ErpPaymentGuard.kt.
${MATE_FOLD_JS}${MATE_WRITE_JS}  const mateNorm = text => mateFold(text).normalize('NFKD').replace(/[^a-z0-9]/gi, '').toLowerCase();
  const matePayLabels = new Set(['onlinepayment', 'onlinepaymenthostel', 'pay', 'paynow',
    'payonline', 'payfees', 'feepayment', 'makepayment', 'proceedtopay', 'checkout',
    'epay', 'mpay', 'quickpay', 'instapay', 'payfee', 'feepay', 'feespay', 'onlinepay',
    'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay', 'googlepay',
    'upi', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue', 'easebuzz',
    'cashfree', 'juspay', 'applyforexamfees', 'applyforexamfee',
    'applyexamfee', 'applyexamfees', 'examfee', 'examfees', 'examinationfee',
    'examinationfees', 'feeexam', 'feesexam', 'feeexamination', 'feesexamination']);
  // Mirrors isBlockedErpTitle: exact labels, any "payment", a standalone/camel-case
  // pay word ("Proceed to Pay Fees", "PayHostel", "Proceed to Checkout"), concatenated
  // pay prefixes, flat compounds ("pleasepaynow", "viapaytm"), the fee-office names
  // (challan, remittance, net banking, NEFT/RTGS/IMPS), "Paying Fees", and the
  // exam-fee application ("Apply for Exam Fees", by needle and by word pair).
  // "Payroll"/"Fees Payable"/"Paying Guest" are information, not an action, and stay
  // clickable: "...payable" after a fee/bill/hostel/online prefix, with only a
  // benign amount/details suffix ("Fees Payable Details", "Bill Payable Amount"),
  // is exempt from that prefix ("feespay"/"feespayablenow" still block), mirroring
  // PAYABLE_PREFIXES natively. The challan/remit/flat-compound rules once lived only
  // natively, so a "Generate Challan" button passed here and rendered its payment
  // content in place with no navigation for native code to judge.
  const mateIsPayLabel = text => {
    const label = mateNorm(text);
    if (!label) return false;
    // "Exam Feedback" starts with the exam-fee letters; it is not an exam fee.
    const examLabel = label.replace(/examinationfeedback/g, '')
      .replace(/examfeedback/g, '');
    if (matePayLabels.has(label) || label.includes('payment') ||
        label.includes('checkout') || examLabel.includes('examfee') ||
        examLabel.includes('examinationfee') || examLabel.includes('feeexam') ||
        examLabel.includes('feesexam') || examLabel.includes('feeexamination') ||
        examLabel.includes('feesexamination')) return true;
    if (['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment', 'checkout',
      'epay', 'mpay', 'quickpay', 'instapay', 'payingfee', 'payfee', 'feepay', 'feespay',
      'onlinepay', 'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay',
      'googlepay', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue',
      'easebuzz', 'cashfree', 'juspay', 'remit', 'challan', 'echallan']
      .some(prefix => label.startsWith(prefix) &&
      !(['feepay', 'feespay', 'onlinepay', 'hostelpay', 'billpay'].includes(prefix) &&
        /^able(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
          .test(label.slice(prefix.length))))) return true;
    if (label.length > 3 && (label.endsWith('pay') || label.endsWith('upi') ||
        label.endsWith('remit'))) return true;
    if (['paynow', 'payonline', 'payfee', 'payfees', 'payhostel', 'paybill',
      'paylink', 'payingfee', 'googlepay', 'paytm', 'phonepe', 'billdesk',
      'ccavenue', 'easebuzz', 'cashfree'].some(token => label.includes(token))) return true;
    if (label.includes('challan') || label.includes('netbanking') ||
        label.includes('internetbanking')) return true;
    // Word boundaries as native titleWords splits them: camel-case, acronym
    // ("UPIPay") and letter/digit ("Pay123", "123Pay"), or the verb hides
    // inside one alphanumeric token here while native refuses the title.
    const words = mateFold(text).normalize('NFKD')
      .replace(/[\u0300-\u036f]/g, '').replace(/([a-z])([A-Z])/g, '$1 $2')
      .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
      .replace(/([a-zA-Z])([0-9])/g, '$1 $2')
      .replace(/([0-9])([a-zA-Z])/g, '$1 $2')
      .split(/[^a-z0-9]+/i).map(word => word.toLowerCase()).filter(Boolean);
    if (words.some(word => ['pay', 'payments', 'checkout', 'epay', 'mpay', 'quickpay',
      'instapay', 'billpay', 'paybill', 'paylink', 'gpay', 'googlepay', 'upi',
      'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue', 'easebuzz',
      'cashfree', 'juspay', 'remit', 'remittance', 'challan', 'echallan',
      'neft', 'rtgs', 'imps'].includes(word))) return true;
    if (words.some((word, i) => word === 'paying' &&
        (words[i + 1] === 'fee' || words[i + 1] === 'fees'))) return true;
    // The exam fee with its words apart or reversed ("Fees for Exam");
    // "Fees Details"/"Exam Feedback" carry one side only and stay clickable.
    return (words.includes('exam') || words.includes('examination')) &&
      (words.includes('fee') || words.includes('fees'));
  };
  // Every name an element carries is checked, not just the first non-empty one: a
  // "Proceed" button whose value/aria-label says "Pay Now" is still a pay action.
  // That includes the accessible name a screen reader announces: aria-labelledby
  // text, and an icon image's alt inside the button/link (textContent never
  // carries an img's alt, so an icon-only Pay button read as nameless here).
  const mateLabelledBy = el => {
    const ids = el && el.getAttribute && el.getAttribute('aria-labelledby');
    if (!ids) return [];
    return ids.split(/\s+/).filter(Boolean)
      .map(id => document.getElementById(id)?.textContent || '');
  };
  const mateHasPayLabel = el => !!el && [
    el.textContent, el.value, el.getAttribute && el.getAttribute('aria-label'),
    el.getAttribute && el.getAttribute('title'), el.getAttribute && el.getAttribute('alt'),
    ...mateLabelledBy(el),
    ...(el.querySelectorAll ? Array.from(el.querySelectorAll('img[alt], [aria-label]'))
      .flatMap(node => [node.getAttribute('alt'), node.getAttribute('aria-label')]) : [])
  ].some(mateIsPayLabel);
  const matePayAttr = value =>
    mateIsPayLabel((value || '').replace(/'[^']*'|"[^"]*"/g, ''));
  const matePayHandler = el => matePayAttr(el?.getAttribute?.('onclick'));
  function mateBlockPayment(event) {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    try { window.flutter_inappwebview?.callHandler('erpPaymentBlocked'); } catch (_) {}
  }
  // The same refusal for a write action while submit is disabled
  // (ErpWriteGuard.kt): the write notice shows instead of the payment one.
  function mateBlockWrite(event) {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    try { window.flutter_inappwebview?.callHandler('erpWriteBlocked'); } catch (_) {}
  }
  function mateRefuseWriteRequest() {
    try { window.flutter_inappwebview?.callHandler('erpWriteBlocked'); } catch (_) {}
  }
  // Repeated (bounded) percent-decode, as native: %2570ayment is payment to a
  // lenient server. Escape by escape, never the whole-string URI decoder:
  // one malformed escape elsewhere in the path/tail (%zz) made it throw
  // and leave every valid escape undecoded, so ?next=%2570ayment&x=%zz read as
  // innocent here while native refused it.
  const mateDecode = value => {
    let out = value;
    for (let i = 0; i < 3; i++) {
      const next = out.replace(/%([0-9a-f]{2})/gi, (match, hex) => {
        const code = parseInt(hex, 16);
        return code >= 0x20 && code <= 0x7e ? String.fromCharCode(code) : match;
      });
      if (next === out) break;
      out = next;
    }
    return out;
  };
  function matePayUrl(url) {
    const path = mateDecode(url.pathname);
    const hostAndPath = url.hostname + path;
    const segments = hostAndPath.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    // Squashed from the segments, a read-only payable segment
    // ("billpayableamount") neutralised so its billpay/feepay letters do
    // not trip the token scan ("billpayablenow" still does), as natively.
    const squashed = segments.map(segment =>
      /^(fee|fees|bill|online|hostel)payable(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
        .test(segment) ? 'amountdue' : segment).join('');
    // The exam-fee route ("applyForExamFees", "exam/fees", "fees/exam"),
    // mirroring native isExamFeeErpRoute; "examFeedback" is not it.
    const examSquashed = squashed.replace(/examinationfeedback/g, '')
      .replace(/examfeedback/g, '');
    if (examSquashed.includes('examfee') ||
      examSquashed.includes('examinationfee') ||
      examSquashed.includes('feeexam') || examSquashed.includes('feesexam') ||
      examSquashed.includes('feeexamination') ||
      examSquashed.includes('feesexamination')) return true;
    if ((segments.includes('exam') || segments.includes('examination')) &&
      (segments.includes('fee') || segments.includes('fees'))) return true;
    // Mirrors isPaymentLikeHostAndPath (ExternalOpen.kt), the one native token list:
    // segment-exact short words, long gateway names anywhere in the squashed
    // host+path, short ones (hdfc, payu, paytm) only at a segment start/end, so
    // company/university is not a gateway while hdfcbank.com still is.
    if (segments.some(s => ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi',
      'gpay', 'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik',
      'challan', 'echallan', 'remit', 'remittance', 'netbanking',
      'internetbanking', 'neft', 'rtgs', 'imps'].includes(s) ||
      (s.length > 3 && s.endsWith('pay')))) return true;
    // Bank-transfer acronyms at a segment edge ("nefttransfer",
    // "transferneft"), never inside an ordinary word ("glimpses").
    if (segments.some(s => ['neft', 'rtgs', 'imps']
      .some(t => s.startsWith(t) || s.endsWith(t)))) return true;
    if (/(onlinepayment|paynow|billdesk|razorpay|ccavenue|easebuzz|sabpaisa|eazypay|cashfree|juspay|phonepe|instamojo|worldline|pinelabs|payment|checkout|googlepay|billpay|paybill|paylink|feepay|payfee|payonline|payfees|proceedtopay|paygateway|freecharge|sbiepay|challan|remit|netbanking)/.test(squashed)) return true;
    if (segments.some(s => ['hdfc', 'payu', 'paytm'].some(t => s.startsWith(t) || s.endsWith(t)))) return true;
    // Mirrors isPaymentLikeUrlTail (ExternalOpen.kt): the query/fragment tail is
    // segment-scanned only, so an SPA '#/checkout' or '?next=/payonline' click is
    // refused in-page like its path spelling, while an opaque ERP token in the
    // tail is not substring-scanned. Native refuses it again if this slips.
    const tail = mateDecode(url.search + url.hash);
    const tailSegments = tail.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    const tailExact = ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi', 'gpay',
      'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik', 'onlinepayment', 'paynow',
      'hdfc', 'billdesk', 'razorpay', 'payu', 'ccavenue', 'easebuzz', 'sabpaisa',
      'eazypay', 'cashfree', 'juspay', 'paytm', 'phonepe', 'instamojo', 'worldline',
      'pinelabs', 'googlepay', 'billpay', 'paybill', 'paylink', 'feepay', 'payfee',
      'payonline', 'payfees', 'proceedtopay', 'paygateway', 'freecharge', 'sbiepay',
      'examfee', 'examfees', 'applyforexamfee', 'applyforexamfees', 'applyexamfee',
      'applyexamfees', 'examinationfee', 'examinationfees', 'feeexam', 'feesexam',
      'feeexamination', 'feesexamination', 'challan', 'echallan', 'remit',
      'remittance', 'netbanking', 'internetbanking', 'neft', 'rtgs', 'imps'];
    // Adjacent exam/fee tail segments are the exam-fee route in the tail
    // ("#/apply/exam/fee", "?next=/fees/exam"), as natively.
    if (tailSegments.some((s, at) =>
        ((s === 'exam' || s === 'examination') &&
          (tailSegments[at + 1] === 'fee' || tailSegments[at + 1] === 'fees')) ||
        ((s === 'fee' || s === 'fees') &&
          (tailSegments[at + 1] === 'exam' || tailSegments[at + 1] === 'examination')))) return true;
    const tailExamNeedle = s => {
      const clean = s.replace(/examinationfeedback/g, '').replace(/examfeedback/g, '');
      return clean.includes('examfee') || clean.includes('examinationfee') ||
        clean.includes('feeexam') || clean.includes('feesexam') ||
        clean.includes('feeexamination') || clean.includes('feesexamination');
    };
    return tailSegments.some(s => tailExact.includes(s) || (s.length > 3 && s.endsWith('pay')) || s.includes('payment') ||
      s.includes('checkout') || s.includes('payonline') || s.includes('payfees') ||
      s.includes('proceedtopay') || s.includes('challan') || s.includes('remit') ||
      s.includes('netbanking') || tailExamNeedle(s) ||
      ['neft', 'rtgs', 'imps'].some(t => s.startsWith(t) || s.endsWith(t)) ||
      ['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment']
        .some(p => s.startsWith(p)));
  }
  // An anchor's ping attribute POSTs to its URLs on click, navigation or not.
  const matePingPay = el => (el.getAttribute('ping') || '').split(/\s+/).filter(Boolean)
    .some(value => matePayRequest(value));
  const matePingWrite = el => (el.getAttribute('ping') || '').split(/\s+/).filter(Boolean)
    .some(value => mateWriteRequest(value));
  document.addEventListener('click', function(event) {
    // An earlier handler already stopped this click: nothing will open, so
    // there is no payment to refuse and no visit to record.
    if (event.defaultPrevented) return;
    const target = event.target instanceof Element
      ? event.target : event.target?.parentElement;
    const link = target?.closest('a[data-url]');
    // A pay button nested inside an innocent menu link is still a pay action:
    // checking the button only when there is no link let exactly that click
    // through, and then reported it as an ordinary menu visit.
    const button = target?.closest(
      'button, input[type="submit"], input[type="button"], input[type="image"], ' +
      '[role="button"], a[onclick]');
    if (button && (mateHasPayLabel(button) || matePayHandler(button))) return mateBlockPayment(event);
    // The file chooser is an upload's first step: refused here, and again
    // natively (Android answers the chooser cancelled, iOS the panel nil).
    if (target?.closest('input[type="file"]')) return mateBlockWrite(event);
    if (button && (mateHasWriteLabel(button) || mateWriteHandler(button))) return mateBlockWrite(event);
    if (link) {
      // The label, the data-url route and the href route are all judged: an
      // innocuous label on a payment endpoint (or a gateway href behind a
      // data-url) is still a payment page, same-origin included.
      const menu = link.getAttribute('data-url') || '';
      const href = link.getAttribute('href') || '';
      let payRoute = false;
      try {
        payRoute = (!!menu && matePayUrl(new URL(menu, document.baseURI))) ||
          (!!href && !href.startsWith('#') && matePayUrl(new URL(link.href, document.baseURI)));
      } catch (_) {}
      if (mateHasPayLabel(link) || matePayHandler(link) || payRoute || matePingPay(link)) return mateBlockPayment(event);
      // A write menu item is refused the same way while submit is disabled:
      // its label, its data-url route and its href route are all judged.
      const writeRoute = (!!menu && mateWriteRoute(menu)) ||
        (!!href && !href.startsWith('#') && mateWriteRoute(link.href));
      if (mateHasWriteLabel(link) || mateWriteHandler(link) || writeRoute || matePingWrite(link)) return mateBlockWrite(event);
    } else {
      const anchor = target?.closest('a[href]');
      if (anchor) {
        let payLink = false;
        try {
          // Same-origin too: ERP's own payment page is still a payment page.
          payLink = matePayUrl(new URL(anchor.href, document.baseURI));
        } catch (_) {}
        if (mateHasPayLabel(anchor) || matePayHandler(anchor) || payLink || matePingPay(anchor)) return mateBlockPayment(event);
        if (mateHasWriteLabel(anchor) || mateWriteHandler(anchor) ||
            mateWriteRoute(anchor.href) || matePingWrite(anchor)) return mateBlockWrite(event);
      }
    }
    // ERP's own Home icon loads the dashboard in place; report it as ''.
    // Matched as a call to home itself: a substring match also claimed
    // gohome()/myhome(), and missed home ().
    let homeEl = null;
    if (!link) {
      for (let node = target; node; node = node.parentElement) {
        const onclick = node.getAttribute?.('onclick') || '';
        if (/(^|[^a-zA-Z0-9_$])home\s*\(/.test(onclick)) { homeEl = node; break; }
      }
    }
    const visitEl = link || homeEl;
    // A disabled menu item opens nothing; recording the visit would put a page
    // the student never reached into history and recents.
    const visitDisabled = !!visitEl &&
      (visitEl.getAttribute('aria-disabled') === 'true' ||
        visitEl.classList?.contains('disabled'));
    if (visitEl && !visitDisabled) {
      const menu = link ? link.getAttribute('data-url') || '' : '';
      const title = link
        ? (link.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 200) : '';
      if (!/(^|\/)download/i.test(menu.split(/[?#]/)[0])) {
        window.__mateCurrentMenu = menu;
        window.__mateCurrentTitle = title;
        try { window.flutter_inappwebview?.callHandler('erpMenuChanged', menu.slice(0, 2049), title); }
        catch (_) {}
      }
    }
  }, true);
  // A form posting off ERP is a gateway hand-off (ERP's own forms post same-origin), and a
  // Pay Now submit is one wherever it posts: neither leaves the page. Native code stops the
  // main frame again if a submit or redirect still gets away.
  document.addEventListener('submit', function(event) {
    if (event.defaultPrevented) return;
    const form = event.target;
    if (!(form instanceof HTMLFormElement)) return;
    // method=dialog closes the dialog and navigates nowhere; it is not a
    // hand-off wherever its action points. A present-but-empty (or otherwise
    // invalid) formmethod is not absent: its invalid-value default is GET,
    // so it must not fall through to the form's dialog and bypass the check.
    const submitterMethod = event.submitter?.getAttribute?.('formmethod');
    const rawMethod = (submitterMethod ?? form.getAttribute('method') ?? 'get').toLowerCase();
    const method = ['get', 'post', 'dialog'].includes(rawMethod) ? rawMethod : 'get';
    if (method === 'dialog') return;
    // The submitter can override the form's action (formaction): that is the real target.
    // getAttribute, never the action property: a control named "action"
    // shadows it with the element itself, and the real target went unjudged.
    // A present-but-empty formaction is not absent either: it submits to the
    // document URL, not to the form's action. A non-empty relative action
    // resolves against document.baseURI (<base href>), as the browser does,
    // never against location.href.
    const submitterAction = event.submitter?.getAttribute?.('formaction');
    const action = submitterAction !== null && submitterAction !== undefined
      ? submitterAction : form.getAttribute('action');
    let offErp = false;
    let payAction = false;
    let writeAction = false;
    let loginAction = false;
    try {
      const url = action ? new URL(action, document.baseURI) : new URL(location.href);
      offErp = url.origin !== location.origin;
      payAction = matePayUrl(url);
      writeAction = mateWriteUrl(url);
      loginAction = url.origin === location.origin &&
        (url.pathname === '/erp/login' || url.pathname.startsWith('/erp/login/'));
    } catch (_) { offErp = true; }
    // The form's own accessible name counts too (not its text: a filter form on a
    // fees page contains the Pay Now button's words without being that action).
    if (offErp || payAction || matePayAttr(form.getAttribute('onsubmit')) ||
        mateHasPayLabel(event.submitter) ||
        mateIsPayLabel(form.getAttribute('aria-label')) ||
        mateIsPayLabel(form.getAttribute('title')) ||
        mateLabelledBy(form).some(mateIsPayLabel)) return mateBlockPayment(event);
    // While submit is disabled a form POST is a write being submitted, not a
    // page being read (ERP loads read pages in place by XHR): stopped here,
    // and again natively. The login form is the one POST that stays — by
    // its route, or by the password field only it carries. A GET form
    // (search, filters) passes unless it aims at a write route, carries a
    // file, or its submitter/form name is the write action.
    const loginForm = loginAction || !!form.querySelector('input[type="password"]');
    if (!loginForm && (method === 'post' || writeAction ||
        !!form.querySelector('input[type="file"]') ||
        mateWriteAttr(form.getAttribute('onsubmit')) ||
        mateHasWriteLabel(event.submitter) ||
        mateIsWriteLabel(form.getAttribute('aria-label')) ||
        mateIsWriteLabel(form.getAttribute('title')) ||
        mateLabelledBy(form).some(mateIsWriteLabel))) mateBlockWrite(event);
  }, true);
  // form.submit() fires no submit event, so the listener above never sees it:
  // a script submitting a gateway form that way sent the POST before native
  // code stopped the page it landed on. Judge it by the same rule here.
  // (iOS's SAME_WINDOW override runs first and strips target=_blank; this
  // wraps it and calls through, so that still happens.)
  const mateFormSubmit = HTMLFormElement.prototype.submit;
  HTMLFormElement.prototype.submit = function() {
    const rawMethod = (this.getAttribute('method') ?? 'get').toLowerCase();
    const method = ['get', 'post', 'dialog'].includes(rawMethod) ? rawMethod : 'get';
    if (method === 'dialog') {
      return mateFormSubmit.call(this);
    }
    let blocked = false;
    let writeBlocked = false;
    let loginAction = false;
    try {
      const action = this.getAttribute('action');
      const url = action ? new URL(action, document.baseURI) : new URL(location.href);
      blocked = url.origin !== location.origin || matePayUrl(url);
      writeBlocked = mateWriteUrl(url);
      loginAction = url.origin === location.origin &&
        (url.pathname === '/erp/login' || url.pathname.startsWith('/erp/login/'));
    } catch (_) { blocked = true; }
    if (blocked || matePayAttr(this.getAttribute('onsubmit')) ||
        mateIsPayLabel(this.getAttribute('aria-label')) ||
        mateIsPayLabel(this.getAttribute('title')) ||
        mateLabelledBy(this).some(mateIsPayLabel)) {
      try { window.flutter_inappwebview?.callHandler('erpPaymentBlocked'); } catch (_) {}
      return;
    }
    // The submit listener's write rule, for the path that fires no event.
    const loginForm = loginAction || !!this.querySelector('input[type="password"]');
    if (!loginForm && (method === 'post' || writeBlocked ||
        !!this.querySelector('input[type="file"]') ||
        mateWriteAttr(this.getAttribute('onsubmit')) ||
        mateIsWriteLabel(this.getAttribute('aria-label')) ||
        mateIsWriteLabel(this.getAttribute('title')) ||
        mateLabelledBy(this).some(mateIsWriteLabel))) {
      mateRefuseWriteRequest();
      return;
    }
    return mateFormSubmit.call(this);
  };
  let active = 0;
  function notify(type, extra) {
    try {
      const bridge = window.flutter_inappwebview;
      if (bridge) bridge.callHandler('erpActivity',
        Object.assign({type: type, id: id, active: active}, extra || {}));
    } catch (_) {}
  }
  function sameOrigin(input) {
    try {
      return new URL(input instanceof Request ? input.url : input,
        document.baseURI).origin === location.origin;
    } catch (_) { return false; }
  }
  function begin() {
    active++;
    notify('activity');
    let ended = false;
    return function() {
      if (ended) return;
      ended = true;
      active = Math.max(0, active - 1);
      notify('activity');
    };
  }
  // ERP's in-place pages are XHR/fetch requests, so a session that ran out while
  // browsing shows up only in them: redirected to the login page, or refused (ERP answers 404
  // when the session behind the page's CSRF token is gone). A refusal is checked by loading
  // /erp/content, as Rust's session check does: it lands on the login page when signed out.
  let probing = 0;
  function landed(url, status) {
    // The login page's own requests (its CAPTCHA) don't count: Kotlin already saw that page.
    if (location.pathname === '/erp/login' || location.pathname.startsWith('/erp/login/')) return;
    try {
      if (!url) return;
      const landedUrl = new URL(url);
      // Only ERP's login page means the session ran out: a cross-origin request that
      // happens to land on some other site's /erp/login, or answer 404, is not a sign-out
      // and must not trigger a re-login or a probe.
      if (landedUrl.origin !== location.origin) return;
      if (landedUrl.pathname === '/erp/login' || landedUrl.pathname.startsWith('/erp/login/')) {
        return notify('login');
      }
    } catch (_) { return; }
    if (originalFetch && (status === 401 || status === 403 || status === 404) && Date.now() - probing > 10000) {
      probing = Date.now();
      originalFetch.call(window, '/erp/content', {credentials: 'same-origin'})
        .then(function(response) { landed(response.url, 0); }, function() {});
    }
  }
  // ERP's in-place pages load by XHR/fetch, so a payment page (or a gateway
  // order) can be reached by request alone, with no navigation for native
  // code to judge — Android's shouldInterceptRequest 403s a payment-shaped
  // request, but WKWebView has no equivalent, so on iOS the request was
  // simply sent. Refuse a payment-like fetch/XHR/beacon here, in the page,
  // on both platforms; ordinary ERP and cross-origin (CAPTCHA) requests
  // pass untouched.
  function matePayRequest(input) {
    try {
      return matePayUrl(new URL(input instanceof Request ? input.url : input,
        document.baseURI));
    } catch (_) { return false; }
  }
  function mateRefusePayRequest() {
    try { window.flutter_inappwebview?.callHandler('erpPaymentBlocked'); } catch (_) {}
  }
  const originalFetch = window.fetch;
  if (originalFetch) window.fetch = function() {
    const args = Array.prototype.slice.call(arguments);
    if (typeof args[0] !== 'string' && !(args[0] instanceof Request) &&
        !(args[0] instanceof URL)) args[0] = String(args[0]);
    if (matePayRequest(args[0])) {
      mateRefusePayRequest();
      return Promise.reject(new TypeError('Payment is not available in MITAOE Mate'));
    }
    // A write-shaped request, or one carrying a file, is a submit by
    // request alone. Read XHR/fetch — ERP's in-place page loads and
    // filters, POST included — passes untouched.
    if (mateWriteRequest(args[0]) || mateBodyHasFile(args[1]?.body)) {
      mateRefuseWriteRequest();
      return Promise.reject(new TypeError('Submitting is not available in MITAOE Mate'));
    }
    const done = sameOrigin(args[0]) ? begin() : function() {};
    try {
      const result = originalFetch.apply(this, args);
      result.then(function(response) { done(); landed(response.url, response.status); }, done);
      return result;
    } catch (error) { done(); throw error; }
  };
  const open = XMLHttpRequest.prototype.open;
  const send = XMLHttpRequest.prototype.send;
  const tracked = new WeakMap();
  XMLHttpRequest.prototype.open = function(method, url) {
    const args = Array.prototype.slice.call(arguments);
    if (typeof args[1] !== 'string') args[1] = String(args[1]);
    const result = open.apply(this, args);
    tracked.set(this, {same: sameOrigin(args[1]), pay: matePayRequest(args[1]), write: mateWriteRequest(args[1])});
    return result;
  };
  XMLHttpRequest.prototype.send = function() {
    const state = tracked.get(this);
    if (state?.pay) {
      mateRefusePayRequest();
      throw new DOMException('Payment is not available in MITAOE Mate', 'AbortError');
    }
    if (state?.write || mateBodyHasFile(arguments[0])) {
      mateRefuseWriteRequest();
      throw new DOMException('Submitting is not available in MITAOE Mate', 'AbortError');
    }
    if (!state?.same) return send.apply(this, arguments);
    const done = begin();
    const xhr = this;
    // One named listener for both jobs: a synchronous throw must remove it too, or a
    // reused XHR object would report the next request's landing once per past failure.
    function onLoadEnd() { done(); landed(xhr.responseURL, xhr.status); }
    this.addEventListener('loadend', onLoadEnd, {once: true});
    try { return send.apply(this, arguments); }
    catch (error) { this.removeEventListener('loadend', onLoadEnd); done(); throw error; }
  };
  const mateBeacon = navigator.sendBeacon?.bind(navigator);
  if (mateBeacon) navigator.sendBeacon = function(url) {
    const args = Array.prototype.slice.call(arguments);
    if (typeof args[0] !== 'string') args[0] = String(args[0]);
    if (matePayRequest(args[0])) {
      mateRefusePayRequest();
      return false;
    }
    if (mateWriteRequest(args[0]) || mateBodyHasFile(args[1])) {
      mateRefuseWriteRequest();
      return false;
    }
    return mateBeacon.apply(navigator, args);
  };
  function ready() { notify('ready'); }
  document.addEventListener('DOMContentLoaded', ready, {once: true});
  window.addEventListener('flutterInAppWebViewPlatformReady', ready, {once: true});
  if (document.readyState !== 'loading') ready();
  window.addEventListener('load', function() {
    const resources = performance.getEntriesByType('resource')
      .filter(r => sameOrigin(r.name) &&
        ['script', 'css', 'img', 'link'].includes(r.initiatorType));
    notify('timing', {
      duration: Math.round(performance.now()),
      resources: resources.length,
      transferBytes: resources.reduce((sum, r) => sum + (r.transferSize || 0), 0),
      // Zero transfer is a cache candidate, not proof of a cache hit.
      zeroTransfer: resources.filter(r => r.transferSize === 0).length
    });
  }, {once: true});
})();
"""

    fun waitForMenu(url: String, requestId: String, title: String = "") = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return;
  if (window.__mateMenuObserver) window.__mateMenuObserver();
  const target = ${jsStringLiteral(url)};
  const targetTitle = ${jsStringLiteral(title)};
  // A stored recent is label + safe route only: Rust strips the enc segment
  // before storing, so its url never exact-matches this session's menu item.
  // Rebase it here, against the live menu: same label, and the item's own
  // safe route (the same stripping) equal to the target's. The enc segment
  // is read from the link being clicked and goes nowhere else — never
  // reported to native, logged or stored. Mirrors erpSafeRoute
  // (ErpRecentRoute.kt) and Rust's sanitized_url/enc_shaped_segment.
${MATE_FOLD_JS}${MATE_WRITE_JS}  const mateNormLabel = text =>
    mateFold(text).normalize('NFKD').replace(/[^a-z0-9]/gi, '').toLowerCase();
  const matePercentDecoded = segment => {
    let out = segment;
    for (let i = 0; i < 3; i++) {
      const next = out.replace(/%([0-9a-f]{2})/gi, (match, hex) => {
        const code = parseInt(hex, 16);
        return code >= 0x20 && code <= 0x7e ? String.fromCharCode(code) : match;
      });
      if (next === out) break;
      out = next;
    }
    return out;
  };
  const mateEncShaped = segment => {
    const token = matePercentDecoded(segment.split(';')[0]).replace(/=+$/, '');
    if (token.length < 20) return false;
    if (/^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(token)) return true;
    if (!/^[A-Za-z0-9+\/._=-]+$/.test(token)) return false;
    const upper = /[A-Z]/.test(token);
    const lower = /[a-z]/.test(token);
    const digit = /[0-9]/.test(token);
    if (upper && lower && digit) return true;
    if (token.length >= 32 && /^[0-9a-f]+$/i.test(token)) return true;
    return token.length >= 32 && digit && (upper || lower) &&
      /^[A-Za-z0-9+\/]+$/.test(token);
  };
  const mateSafeRoute = value => {
    const trimmed = (value || '').replace(/[\t\r\n]/g, '')
      .replace(/^[\x00-\x20]+|[\x00-\x20]+$/g, '');
    const main = trimmed.split(/[?#]/)[0];
    let prefix = '';
    let path = main;
    const colon = main.indexOf(':');
    const schemeText = colon > 0 ? main.slice(0, colon) : '';
    let authorityAt = -1;
    if (/^[A-Za-z][A-Za-z0-9+.-]*$/.test(schemeText)) {
      const slashes = main.slice(colon + 1).match(/^[/\\]*/)[0].length;
      if (['http', 'https', 'ws', 'wss', 'ftp'].includes(schemeText.toLowerCase()) ||
          slashes >= 2) authorityAt = colon + 1 + slashes;
    } else {
      const slashes = main.match(/^[/\\]*/)[0].length;
      if (slashes >= 2) authorityAt = slashes;
    }
    if (authorityAt >= 0) {
      const rest = main.slice(authorityAt);
      const authority = rest.split(/[/\\]/)[0];
      const host = authority.split('@').pop().split(':')[0];
      if (!host.includes('.') && mateEncShaped(host)) return '';
      const at = authority.lastIndexOf('@');
      const noUserinfo = at >= 0
        ? main.slice(0, authorityAt) + rest.slice(at + 1) : main;
      const pathAt = noUserinfo.slice(authorityAt).search(/[/\\]/);
      if (pathAt < 0) return noUserinfo;
      prefix = noUserinfo.slice(0, authorityAt + pathAt);
      path = noUserinfo.slice(authorityAt + pathAt);
    }
    const kept = [];
    let changed = false;
    for (const segment of path.split(/[/\\]/)) {
      if (!segment || segment === '.' || segment === '..') {
        kept.push(segment);
        continue;
      }
      const core = segment.split(';')[0];
      if (core.length !== segment.length) changed = true;
      if (!core || mateEncShaped(core)) {
        changed = true;
        continue;
      }
      kept.push(core);
    }
    if (!changed) return prefix + path;
    const segments = kept.filter(Boolean);
    if (!segments.some(segment => segment !== '.' && segment !== '..')) return '';
    let route = (path.startsWith('/') || path.startsWith('\\') ? path[0] : '') +
      segments.join('/');
    if ((path.endsWith('/') || path.endsWith('\\')) && !route.endsWith('/')) route += '/';
    return prefix + route;
  };
  let finished = false;
  let timer;
  const observer = new MutationObserver(attempt);
  function finish(found) {
    if (finished) return;
    finished = true;
    observer.disconnect();
    clearTimeout(timer);
    window.__mateMenuObserver = null;
    // A planted/fake bridge may throw; that must not stop the click below, which
    // runs after finish(true) and is the whole point of finding the link.
    try {
      window.flutter_inappwebview?.callHandler('erpMenuResult',
        ${jsStringLiteral(requestId)}, found);
    } catch (_) {}
  }
  function attempt() {
    if (finished) return;
    const allLinks = Array.from(document.querySelectorAll('a[data-url]'));
    const exact = allLinks.filter(link => link.getAttribute('data-url') === target);
    // No exact data-url: a stored recent's safe route, rebased onto the
    // current menu item carrying this session's enc segment — label and
    // safe-route suffix must both match, so an innocent recent can never
    // land on a same-route item under a payment label (or any other label).
    const targetSafe = mateSafeRoute(target);
    const targetLabel = mateNormLabel(targetTitle);
    const links = exact.length ? exact : (targetSafe && targetLabel
      ? allLinks.filter(link =>
          mateSafeRoute(link.getAttribute('data-url') || '') === targetSafe &&
          mateNormLabel(link.textContent) === targetLabel)
      : []);
    if (!links.length) return;
    // Every link that could be this page is judged below, not only the one
    // clicked: any link with the same safe route (whatever its label) or
    // the same exact data-url as a match. The data-url is opaque, so an
    // innocent duplicate label cannot prove a different page from the
    // payment one sharing its route.
    const judged = allLinks.filter(link => links.includes(link) ||
      (targetSafe && mateSafeRoute(link.getAttribute('data-url') || '') === targetSafe) ||
      links.some(match => match.getAttribute('data-url') === link.getAttribute('data-url')));
    // A disabled link click()s to nothing: reporting it found would clear the
    // wait with no page opened and no failure notice. Keep waiting (it may
    // enable) and let the timer answer honestly. The payment check below
    // still judges every judged link, disabled or not.
    const enabled = links.filter(link =>
      link.getAttribute('aria-disabled') !== 'true' &&
      !link.classList.contains('disabled') && !link.hasAttribute('disabled'));
    // Payment pages are never opened, even when asked for by URL (a recent page recorded
    // before the exclusion, say): found, refused with the notice, not a failure to open.
    // Mirrors isBlockedErpTitle, standalone pay words and the exam-fee
    // application ("Apply for Exam Fees") included; every name the
    // link carries is checked, as in ACTIVITY (alt included).
    const payLabel = text => {
      const label = mateFold(text).normalize('NFKD').replace(/[^a-z0-9]/gi, '').toLowerCase();
      if (!label) return false;
      // "Exam Feedback" starts with the exam-fee letters; it is not an exam fee.
      const examLabel = label.replace(/examinationfeedback/g, '')
        .replace(/examfeedback/g, '');
      if (examLabel.includes('examfee') || examLabel.includes('examinationfee') ||
        examLabel.includes('feeexam') || examLabel.includes('feesexam') ||
        examLabel.includes('feeexamination') || examLabel.includes('feesexamination') ||
        label.includes('payment') || label.includes('checkout') ||
        ['pay', 'paynow', 'payonline', 'payfees', 'makepayment', 'proceedtopay',
        'onlinepayment', 'onlinepaymenthostel', 'feepayment', 'checkout', 'epay',
        'mpay', 'quickpay', 'instapay', 'payfee', 'feepay', 'feespay', 'onlinepay',
        'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay',
        'googlepay', 'upi', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue',
        'easebuzz', 'cashfree', 'juspay', 'applyforexamfees', 'applyforexamfee',
        'applyexamfee', 'applyexamfees', 'examfee', 'examfees', 'examinationfee',
        'examinationfees', 'feeexam', 'feesexam', 'feeexamination',
        'feesexamination'].includes(label)) return true;
      if (['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment', 'checkout',
        'epay', 'mpay', 'quickpay', 'instapay', 'payingfee', 'payfee', 'feepay', 'feespay',
        'onlinepay', 'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay',
        'googlepay', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue',
        'easebuzz', 'cashfree', 'juspay', 'remit', 'challan', 'echallan']
        .some(prefix => label.startsWith(prefix) &&
      !(['feepay', 'feespay', 'onlinepay', 'hostelpay', 'billpay'].includes(prefix) &&
        /^able(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
          .test(label.slice(prefix.length))))) return true;
      // Flat compounds and fee-office names, mirroring ACTIVITY/isBlockedErpTitle:
      // this copy once lacked them, so a "Fee Challan" link was clicked here
      // while search and native refused it.
      if (label.length > 3 && (label.endsWith('pay') || label.endsWith('upi') ||
          label.endsWith('remit'))) return true;
      if (['paynow', 'payonline', 'payfee', 'payfees', 'payhostel', 'paybill',
        'paylink', 'payingfee', 'googlepay', 'paytm', 'phonepe', 'billdesk',
        'ccavenue', 'easebuzz', 'cashfree'].some(token => label.includes(token))) return true;
      if (label.includes('challan') || label.includes('netbanking') ||
          label.includes('internetbanking')) return true;
      const words = mateFold(text).normalize('NFKD')
        .replace(/[\u0300-\u036f]/g, '').replace(/([a-z])([A-Z])/g, '$1 $2')
        .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
        .replace(/([a-zA-Z])([0-9])/g, '$1 $2')
        .replace(/([0-9])([a-zA-Z])/g, '$1 $2')
        .split(/[^a-z0-9]+/i).map(word => word.toLowerCase()).filter(Boolean);
      if (words.some(word => ['pay', 'payments', 'checkout', 'epay', 'mpay', 'quickpay',
        'instapay', 'billpay', 'paybill', 'paylink', 'gpay', 'googlepay', 'upi',
      'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue', 'easebuzz',
      'cashfree', 'juspay', 'remit', 'remittance', 'challan', 'echallan',
      'neft', 'rtgs', 'imps'].includes(word))) return true;
      if (words.some((word, i) => word === 'paying' &&
          (words[i + 1] === 'fee' || words[i + 1] === 'fees'))) return true;
      // The exam fee with its words apart or reversed ("Fees for Exam");
      // "Fees Details"/"Exam Feedback" carry one side only and stay clickable.
      return (words.includes('exam') || words.includes('examination')) &&
        (words.includes('fee') || words.includes('fees'));
    };
    const payName = link => [
      link.textContent, link.getAttribute('aria-label'), link.getAttribute('title'),
      link.getAttribute('alt'),
      ...(link.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean)
        .map(id => document.getElementById(id)?.textContent || ''),
      ...Array.from(link.querySelectorAll('img[alt], [aria-label]'))
        .flatMap(node => [node.getAttribute('alt'), node.getAttribute('aria-label')])
    ].some(payLabel);
    // The route itself too: an innocuous label on a payment endpoint is still a
    // payment page (native isPaymentLikeErpMenuUrl refuses it before this runs;
    // this is the in-page refusal if a caller asks by URL directly). Mirrors
    // ACTIVITY's matePayUrl, tail included: this copy had drifted — no
    // payonline/payfees/proceedtopay tokens and no query/fragment scan, so a
    // target like student/content?next=/payonline or app#/checkout was
    // clicked here while every other route refused it.
    const payDecode = value => {
      let out = value;
      for (let i = 0; i < 3; i++) {
        const next = out.replace(/%([0-9a-f]{2})/gi, (match, hex) => {
          const code = parseInt(hex, 16);
          return code >= 0x20 && code <= 0x7e ? String.fromCharCode(code) : match;
        });
        if (next === out) break;
        out = next;
      }
      return out;
    };
    const payRoute = value => {
      if (!value || value.startsWith('#')) return false;
      let parsed;
      let hostAndPath;
      try {
        parsed = new URL(value, document.baseURI);
        hostAndPath = parsed.hostname + payDecode(parsed.pathname);
      } catch (_) { return false; }
      const segments = hostAndPath.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
      // Squashed from the segments, a read-only payable segment
      // ("billpayableamount") neutralised so its billpay/feepay letters do
      // not trip the token scan ("billpayablenow" still does), as natively.
      const squashed = segments.map(segment =>
        /^(fee|fees|bill|online|hostel)payable(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
          .test(segment) ? 'amountdue' : segment).join('');
      // The exam-fee route ("applyForExamFees", "exam/fees", "fees/exam"),
      // mirroring native isExamFeeErpRoute; "examFeedback" is not it.
      const examSquashed = squashed.replace(/examinationfeedback/g, '')
        .replace(/examfeedback/g, '');
      if (examSquashed.includes('examfee') ||
        examSquashed.includes('examinationfee') ||
        examSquashed.includes('feeexam') || examSquashed.includes('feesexam') ||
        examSquashed.includes('feeexamination') ||
        examSquashed.includes('feesexamination')) return true;
      if ((segments.includes('exam') || segments.includes('examination')) &&
        (segments.includes('fee') || segments.includes('fees'))) return true;
      if (segments.some(s => ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi',
        'gpay', 'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik',
        'challan', 'echallan', 'remit', 'remittance', 'netbanking',
        'internetbanking', 'neft', 'rtgs', 'imps'].includes(s) ||
        (s.length > 3 && s.endsWith('pay')))) return true;
      // Bank-transfer acronyms at a segment edge ("nefttransfer",
      // "transferneft"), never inside an ordinary word ("glimpses").
      if (segments.some(s => ['neft', 'rtgs', 'imps']
        .some(t => s.startsWith(t) || s.endsWith(t)))) return true;
      if (/(onlinepayment|paynow|billdesk|razorpay|ccavenue|easebuzz|sabpaisa|eazypay|cashfree|juspay|phonepe|instamojo|worldline|pinelabs|payment|checkout|googlepay|billpay|paybill|paylink|feepay|payfee|payonline|payfees|proceedtopay|paygateway|freecharge|sbiepay|challan|remit|netbanking)/.test(squashed)) return true;
      if (segments.some(s => ['hdfc', 'payu', 'paytm'].some(t => s.startsWith(t) || s.endsWith(t)))) return true;
      const tail = payDecode(parsed.search + parsed.hash);
      const tailSegments = tail.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
      const tailExact = ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi', 'gpay',
        'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik', 'onlinepayment', 'paynow',
        'hdfc', 'billdesk', 'razorpay', 'payu', 'ccavenue', 'easebuzz', 'sabpaisa',
        'eazypay', 'cashfree', 'juspay', 'paytm', 'phonepe', 'instamojo', 'worldline',
        'pinelabs', 'googlepay', 'billpay', 'paybill', 'paylink', 'feepay', 'payfee',
        'payonline', 'payfees', 'proceedtopay', 'paygateway', 'freecharge', 'sbiepay',
        'examfee', 'examfees', 'applyforexamfee', 'applyforexamfees', 'applyexamfee',
        'applyexamfees', 'examinationfee', 'examinationfees', 'feeexam', 'feesexam',
        'feeexamination', 'feesexamination', 'challan', 'echallan', 'remit',
        'remittance', 'netbanking', 'internetbanking', 'neft', 'rtgs', 'imps'];
      // Adjacent exam/fee tail segments are the exam-fee route in the tail
      // ("#/apply/exam/fee", "?next=/fees/exam"), as natively.
      if (tailSegments.some((s, at) =>
          ((s === 'exam' || s === 'examination') &&
            (tailSegments[at + 1] === 'fee' || tailSegments[at + 1] === 'fees')) ||
          ((s === 'fee' || s === 'fees') &&
            (tailSegments[at + 1] === 'exam' || tailSegments[at + 1] === 'examination')))) return true;
      const tailExamNeedle = s => {
        const clean = s.replace(/examinationfeedback/g, '').replace(/examfeedback/g, '');
        return clean.includes('examfee') || clean.includes('examinationfee') ||
          clean.includes('feeexam') || clean.includes('feesexam') ||
          clean.includes('feeexamination') || clean.includes('feesexamination');
      };
      return tailSegments.some(s => tailExact.includes(s) || (s.length > 3 && s.endsWith('pay')) || s.includes('payment') ||
        s.includes('checkout') || s.includes('payonline') || s.includes('payfees') ||
        s.includes('proceedtopay') || s.includes('challan') || s.includes('remit') ||
        s.includes('netbanking') || tailExamNeedle(s) ||
        ['neft', 'rtgs', 'imps'].some(t => s.startsWith(t) || s.endsWith(t)) ||
        ['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment']
          .some(p => s.startsWith(p)));
    };
    if (payRoute(target) || judged.some(link => payName(link) ||
        payRoute(link.getAttribute('data-url')) ||
        payRoute(link.getAttribute('href')))) {
      try { window.flutter_inappwebview?.callHandler('erpPaymentBlocked'); } catch (_) {}
      finish(true);
      return;
    }
    // A write action is never opened either, even when asked for by URL (a
    // recent recorded before the guard, say): found, refused with the
    // write notice, not a failure to open.
    if (mateWriteRoute(target) || judged.some(link => mateHasWriteLabel(link) ||
        mateWriteRoute(link.getAttribute('data-url')) ||
        mateWriteRoute(link.getAttribute('href')))) {
      try { window.flutter_inappwebview?.callHandler('erpWriteBlocked'); } catch (_) {}
      finish(true);
      return;
    }
    if (!enabled.length) return;
    finish(true);
    enabled[0].click();
  }
  window.__mateMenuObserver = () => { finished = true; observer.disconnect(); clearTimeout(timer); };
  // No documentElement yet is not a dead end: the timer still answers, and
  // attempt() below still runs once the DOM exists at injection time.
  if (document.documentElement) {
    observer.observe(document.documentElement, {childList: true, subtree: true});
  }
  timer = setTimeout(() => finish(false), 10000);
  attempt();
})();
"""

    // Not const: interpolates MATE_FOLD_JS.
    val PAGES = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return [];
  const sidebar = document.getElementById('expandedSideBar');
  if (!sidebar) return [];
  const seen = new Set();
  // The ERP payment menu items are never listed: normalised-label exclusion mirroring Rust's
  // EXCLUDED_MENU_LABELS (ASCII alphanumerics, lower-cased), so no search result can open one.
  // Mirrors isBlockedErpTitle, standalone "pay" word and the exam-fee
  // application ("Apply for Exam Fees", by needle and by word pair) included.
  const excluded = new Set(['onlinepayment', 'onlinepaymenthostel', 'pay', 'paynow',
    'payonline', 'payfees', 'feepayment', 'makepayment', 'proceedtopay', 'checkout',
    'epay', 'mpay', 'quickpay', 'instapay', 'payfee', 'feepay', 'feespay', 'onlinepay',
    'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay', 'googlepay',
    'upi', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue', 'easebuzz',
    'cashfree', 'juspay', 'applyforexamfees', 'applyforexamfee',
    'applyexamfee', 'applyexamfees', 'examfee', 'examfees', 'examinationfee',
    'examinationfees', 'feeexam', 'feesexam', 'feeexamination', 'feesexamination']);
${MATE_FOLD_JS}${MATE_WRITE_JS}  const payLabel = text => {
    const label = mateFold(text).normalize('NFKD').replace(/[^a-z0-9]/gi, '').toLowerCase();
    if (!label) return false;
    // "Exam Feedback" starts with the exam-fee letters; it is not an exam fee.
    const examLabel = label.replace(/examinationfeedback/g, '')
      .replace(/examfeedback/g, '');
    if (excluded.has(label) || label.includes('payment') ||
        label.includes('checkout') || examLabel.includes('examfee') ||
        examLabel.includes('examinationfee') || examLabel.includes('feeexam') ||
        examLabel.includes('feesexam') || examLabel.includes('feeexamination') ||
        examLabel.includes('feesexamination')) return true;
    if (['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment', 'checkout',
      'epay', 'mpay', 'quickpay', 'instapay', 'payingfee', 'payfee', 'feepay', 'feespay',
      'onlinepay', 'hostelpay', 'payhostel', 'billpay', 'paybill', 'paylink', 'gpay',
      'googlepay', 'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue',
      'easebuzz', 'cashfree', 'juspay', 'remit', 'challan', 'echallan']
      .some(prefix => label.startsWith(prefix) &&
      !(['feepay', 'feespay', 'onlinepay', 'hostelpay', 'billpay'].includes(prefix) &&
        /^able(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
          .test(label.slice(prefix.length))))) return true;
    // Flat compounds and fee-office names, mirroring ACTIVITY/isBlockedErpTitle:
    // this copy once lacked them, so a "Fee Challan" item was listed here
    // while native search filtering refused it.
    if (label.length > 3 && (label.endsWith('pay') || label.endsWith('upi') ||
        label.endsWith('remit'))) return true;
    if (['paynow', 'payonline', 'payfee', 'payfees', 'payhostel', 'paybill',
      'paylink', 'payingfee', 'googlepay', 'paytm', 'phonepe', 'billdesk',
      'ccavenue', 'easebuzz', 'cashfree'].some(token => label.includes(token))) return true;
    if (label.includes('challan') || label.includes('netbanking') ||
        label.includes('internetbanking')) return true;
    const words = mateFold(text).normalize('NFKD')
      .replace(/[\u0300-\u036f]/g, '').replace(/([a-z])([A-Z])/g, '$1 $2')
      .replace(/([A-Z]+)([A-Z][a-z])/g, '$1 $2')
      .replace(/([a-zA-Z])([0-9])/g, '$1 $2')
      .replace(/([0-9])([a-zA-Z])/g, '$1 $2')
      .split(/[^a-z0-9]+/i).map(word => word.toLowerCase()).filter(Boolean);
    if (words.some(word => ['pay', 'payments', 'checkout', 'epay', 'mpay', 'quickpay',
      'instapay', 'billpay', 'paybill', 'paylink', 'gpay', 'googlepay', 'upi',
      'paytm', 'phonepe', 'razorpay', 'billdesk', 'ccavenue', 'easebuzz',
      'cashfree', 'juspay', 'remit', 'remittance', 'challan', 'echallan',
      'neft', 'rtgs', 'imps'].includes(word))) return true;
    if (words.some((word, i) => word === 'paying' &&
        (words[i + 1] === 'fee' || words[i + 1] === 'fees'))) return true;
    // The exam fee with its words apart or reversed ("Fees for Exam");
    // "Fees Details"/"Exam Feedback" carry one side only and stay clickable.
    return (words.includes('exam') || words.includes('examination')) &&
      (words.includes('fee') || words.includes('fees'));
  };
  const payName = link => [
    link.textContent, link.getAttribute('aria-label'), link.getAttribute('title'),
    link.getAttribute('alt'),
    ...(link.getAttribute('aria-labelledby') || '').split(/\s+/).filter(Boolean)
      .map(id => document.getElementById(id)?.textContent || ''),
    ...Array.from(link.querySelectorAll('img[alt], [aria-label]'))
      .flatMap(node => [node.getAttribute('alt'), node.getAttribute('aria-label')])
  ].some(payLabel);
  // The route too, mirroring ACTIVITY's matePayUrl: a payment endpoint (or a
  // gateway href) behind an innocuous label is still a payment page, and
  // listing it here offered it in search even though the tap was refused
  // later. Native filters the data-url route again; the href never reaches
  // native, so this is the only place it can be judged before listing.
  const payDecode = value => {
    let out = value;
    for (let i = 0; i < 3; i++) {
      const next = out.replace(/%([0-9a-f]{2})/gi, (match, hex) => {
        const code = parseInt(hex, 16);
        return code >= 0x20 && code <= 0x7e ? String.fromCharCode(code) : match;
      });
      if (next === out) break;
      out = next;
    }
    return out;
  };
  const payRoute = value => {
    if (!value || value.startsWith('#')) return false;
    let parsed;
    let hostAndPath;
    try {
      parsed = new URL(value, document.baseURI);
      hostAndPath = parsed.hostname + payDecode(parsed.pathname);
    } catch (_) { return false; }
    const segments = hostAndPath.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    // Squashed from the segments, a read-only payable segment
    // ("billpayableamount") neutralised so its billpay/feepay letters do
    // not trip the token scan ("billpayablenow" still does), as natively.
    const squashed = segments.map(segment =>
      /^(fee|fees|bill|online|hostel)payable(information|details?|amounts?|balance|status|summary|history|statement|total|info)*$/
        .test(segment) ? 'amountdue' : segment).join('');
    // The exam-fee route ("applyForExamFees", "exam/fees", "fees/exam"),
    // mirroring native isExamFeeErpRoute; "examFeedback" is not it.
    const examSquashed = squashed.replace(/examinationfeedback/g, '')
      .replace(/examfeedback/g, '');
    if (examSquashed.includes('examfee') ||
      examSquashed.includes('examinationfee') ||
      examSquashed.includes('feeexam') || examSquashed.includes('feesexam') ||
      examSquashed.includes('feeexamination') ||
      examSquashed.includes('feesexamination')) return true;
    if ((segments.includes('exam') || segments.includes('examination')) &&
      (segments.includes('fee') || segments.includes('fees'))) return true;
    if (segments.some(s => ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi',
      'gpay', 'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik',
      'challan', 'echallan', 'remit', 'remittance', 'netbanking',
      'internetbanking', 'neft', 'rtgs', 'imps'].includes(s) ||
      (s.length > 3 && s.endsWith('pay')))) return true;
    // Bank-transfer acronyms at a segment edge ("nefttransfer",
    // "transferneft"), never inside an ordinary word ("glimpses").
    if (segments.some(s => ['neft', 'rtgs', 'imps']
      .some(t => s.startsWith(t) || s.endsWith(t)))) return true;
    if (/(onlinepayment|paynow|billdesk|razorpay|ccavenue|easebuzz|sabpaisa|eazypay|cashfree|juspay|phonepe|instamojo|worldline|pinelabs|payment|checkout|googlepay|billpay|paybill|paylink|feepay|payfee|payonline|payfees|proceedtopay|paygateway|freecharge|sbiepay|challan|remit|netbanking)/.test(squashed)) return true;
    if (segments.some(s => ['hdfc', 'payu', 'paytm'].some(t => s.startsWith(t) || s.endsWith(t)))) return true;
    const tail = payDecode(parsed.search + parsed.hash);
    const tailSegments = tail.toLowerCase().split(/[^a-z0-9]+/).filter(Boolean);
    const tailExact = ['pay', 'payment', 'payments', 'checkout', 'gateway', 'upi', 'gpay',
      'stripe', 'paypal', 'adyen', 'bharatpe', 'mobikwik', 'onlinepayment', 'paynow',
      'hdfc', 'billdesk', 'razorpay', 'payu', 'ccavenue', 'easebuzz', 'sabpaisa',
      'eazypay', 'cashfree', 'juspay', 'paytm', 'phonepe', 'instamojo', 'worldline',
      'pinelabs', 'googlepay', 'billpay', 'paybill', 'paylink', 'feepay', 'payfee',
      'payonline', 'payfees', 'proceedtopay', 'paygateway', 'freecharge', 'sbiepay',
      'examfee', 'examfees', 'applyforexamfee', 'applyforexamfees', 'applyexamfee',
      'applyexamfees', 'examinationfee', 'examinationfees', 'feeexam', 'feesexam',
      'feeexamination', 'feesexamination', 'challan', 'echallan', 'remit',
      'remittance', 'netbanking', 'internetbanking', 'neft', 'rtgs', 'imps'];
    // Adjacent exam/fee tail segments are the exam-fee route in the tail
    // ("#/apply/exam/fee", "?next=/fees/exam"), as natively.
    if (tailSegments.some((s, at) =>
        ((s === 'exam' || s === 'examination') &&
          (tailSegments[at + 1] === 'fee' || tailSegments[at + 1] === 'fees')) ||
        ((s === 'fee' || s === 'fees') &&
          (tailSegments[at + 1] === 'exam' || tailSegments[at + 1] === 'examination')))) return true;
    const tailExamNeedle = s => {
      const clean = s.replace(/examinationfeedback/g, '').replace(/examfeedback/g, '');
      return clean.includes('examfee') || clean.includes('examinationfee') ||
        clean.includes('feeexam') || clean.includes('feesexam') ||
        clean.includes('feeexamination') || clean.includes('feesexamination');
    };
    return tailSegments.some(s => tailExact.includes(s) || (s.length > 3 && s.endsWith('pay')) || s.includes('payment') ||
      s.includes('checkout') || s.includes('payonline') || s.includes('payfees') ||
      s.includes('proceedtopay') || s.includes('challan') || s.includes('remit') ||
      s.includes('netbanking') || tailExamNeedle(s) ||
      ['neft', 'rtgs', 'imps'].some(t => s.startsWith(t) || s.endsWith(t)) ||
      ['paynow', 'payonline', 'payfees', 'proceedtopay', 'makepayment']
        .some(p => s.startsWith(p)));
  };
  const links = Array.from(sidebar.querySelectorAll('a[data-url]'));
  // A URL listed under both a payment title and an innocent one is dropped entirely:
  // the data-url is opaque, so the innocent label cannot prove a different page.
  const blockedUrls = new Set(links
    .filter(link => payName(link) ||
      payRoute(link.getAttribute('data-url')) || payRoute(link.getAttribute('href')) ||
      // Write actions are never listed while submit is disabled, by label
      // or by route, as payment items are not.
      mateHasWriteLabel(link) ||
      mateWriteRoute(link.getAttribute('data-url')) ||
      mateWriteRoute(link.getAttribute('href')))
    .map(link => link.getAttribute('data-url') || ''));
  return links.flatMap(link => {
    const url = link.getAttribute('data-url') || '';
    // Bounded before crossing the bridge, as native bounds it after: a huge
    // sidebar title must not become a huge JSON payload first.
    const title = (link.textContent || '').trim().replace(/\s+/g, ' ').slice(0, 200);
    if (!url || url.length > 2048 || !title || seen.has(url) || blockedUrls.has(url) ||
        /(^|\/)download/i.test(url.split(/[?#]/)[0])) return [];
    seen.add(url);
    const section = (link.closest('.accordion-item')
      ?.querySelector('.accordion-header')?.textContent?.trim()
      .replace(/\s+/g, ' ') || '').slice(0, 200);
    return [{url: url, title: title, section: section}];
  });
})();
"""

    const val CLOSE_OVERLAY = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return false;
  const bs = window.bootstrap;
  const modals = Array.from(document.querySelectorAll('.modal.show'));
  if (modals.length) {
    const modal = modals[modals.length - 1];
    const instance = bs?.Modal?.getInstance(modal);
    if (instance) { instance.hide(); return true; }
    // Only claim the back press when something actually closed: a modal with no
    // Bootstrap instance and no dismiss control would otherwise swallow every back.
    // A disabled dismiss control is the same trap: click() on it does nothing,
    // so claiming the press would swallow every back until it re-enables.
    // And do not fall through: closing a dropdown/panel underneath a modal that
    // is still open claims the press for something the student cannot see.
    const dismiss = modal.querySelector('[data-bs-dismiss="modal"]:not([disabled])');
    if (dismiss && dismiss.getAttribute('aria-disabled') !== 'true') {
      dismiss.click(); return true;
    }
    return false;
  }
  const canvas = document.querySelector('.offcanvas.show');
  if (canvas) {
    const instance = bs?.Offcanvas?.getInstance(canvas);
    if (instance) { instance.hide(); return true; }
    const dismiss = canvas.querySelector('[data-bs-dismiss="offcanvas"]:not([disabled])');
    if (dismiss && dismiss.getAttribute('aria-disabled') !== 'true') {
      dismiss.click(); return true;
    }
    return false;
  }
  const dropdown = document.querySelector('.dropdown-menu.show');
  if (dropdown) {
    const toggle = dropdown.parentElement
      ?.querySelector('[data-bs-toggle="dropdown"]');
    const instance = toggle && bs?.Dropdown?.getInstance(toggle);
    if (instance) instance.hide();
    else {
      dropdown.classList.remove('show');
      toggle?.setAttribute('aria-expanded', 'false');
      toggle?.classList.remove('show');
    }
    return true;
  }
  const panel = document.getElementById('sidePanel');
  if (panel && !panel.classList.contains('d-none')) {
    panel.classList.add('d-none');
    return true;
  }
  return false;
})();
"""

    const val HOME = """
(function() {
  if (location.origin !== 'https://mitaoe.mastersofterp.in') return false;
  if (typeof window.home !== 'function') return false;
  const menu = window.__mateCurrentMenu;
  const title = window.__mateCurrentTitle;
  window.__mateCurrentMenu = '';
  window.__mateCurrentTitle = '';
  try {
    window.home();
  } catch (_) {
    // Home did not open: restore the markers and let native reload instead of
    // recording a visit to a dashboard that never showed.
    window.__mateCurrentMenu = menu;
    window.__mateCurrentTitle = title;
    return false;
  }
  return true;
})();
"""

    const val DARK_MODE = """
(function() {
  const existing = document.getElementById('dark-mode-style');
  if (existing && existing.dataset.mateStyle) return;
  if (document.getElementById('mate-dark-mode-style')) return;
  // An ERP element already carrying this id is ERP's, not ours to delete: disable
  // it while our style is on and give it back on removal (REMOVE_DARK_MODE).
  // preferences() runs on every page load, dark or not, so removing it here or
  // there would destroy ERP's own styling for the rest of the page's life.
  if (existing) {
    existing.dataset.mateDisabled = existing.disabled ? '1' : '0';
    existing.disabled = true;
  }

  const style = document.createElement('style');
  style.id = existing ? 'mate-dark-mode-style' : 'dark-mode-style';
  style.dataset.mateStyle = '1';
  style.textContent = `
    html {
      filter: invert(1) hue-rotate(180deg) !important;
      background-color: #000 !important;
    }
    img, video, [style*="background-image"] {
      filter: invert(1) hue-rotate(180deg) !important;
    }
  `;
  (document.head || document.documentElement).appendChild(style);
})();
"""

    const val REMOVE_DARK_MODE = """
(function() {
  const mate = document.getElementById('mate-dark-mode-style');
  if (mate) mate.remove();
  const style = document.getElementById('dark-mode-style');
  if (!style) return;
  if (style.dataset.mateStyle) {
    style.remove();
  } else if (style.dataset.mateDisabled !== undefined) {
    style.disabled = style.dataset.mateDisabled === '1';
    delete style.dataset.mateDisabled;
  }
})();
"""

    const val RESET_SPACING = """
(function() {
  const mateStyle = document.getElementById('mate-custom-spacing-style');
  if (mateStyle) mateStyle.remove();
  const customStyle = document.getElementById('custom-spacing-style');
  if (customStyle && customStyle.dataset.mateStyle) {
    customStyle.remove();
  } else if (customStyle && customStyle.dataset.mateDisabled !== undefined) {
    // ERP's own style, disabled while compact was on: give it back as it was.
    customStyle.disabled = customStyle.dataset.mateDisabled === '1';
    delete customStyle.dataset.mateDisabled;
  }
  // Compact mode also forced an inline body padding-top (KEEP_HEADER_SPACE); turning
  // compact off must give ERP its own value back, not leave the forced one behind.
  if (document.body && document.body.dataset.mateHeaderSpace !== undefined) {
    const original = document.body.dataset.mateHeaderSpace;
    if (original) {
      const split = original.lastIndexOf('|');
      document.body.style.setProperty(
        'padding-top', original.slice(0, split), original.slice(split + 1));
    } else {
      document.body.style.removeProperty('padding-top');
    }
    delete document.body.dataset.mateHeaderSpace;
  }
})();
"""

    const val RESET_DESKTOP_MODE = """
(function () {
  // Only undo what DESKTOP_MODE did: preferences() runs on every page load with
  // desktop off too, and rewriting ERP's viewport there (dropping viewport-fit,
  // maximum-scale, …) changed pages the student never asked to change.
  document.querySelectorAll('meta[name=viewport]').forEach(viewport => {
    if (viewport.dataset.mateViewportCreated) {
      viewport.remove();
    } else if (viewport.dataset.mateViewport !== undefined) {
      if (viewport.dataset.mateViewport) {
        viewport.setAttribute('content', viewport.dataset.mateViewport);
      } else {
        viewport.removeAttribute('content');
      }
      delete viewport.dataset.mateViewport;
    }
  });
})();
"""

    const val DESKTOP_MODE = """
(function() {
  var viewportWidth = 1024;
  var viewports = document.querySelectorAll("meta[name=viewport]");

  if (viewports.length) {
    viewports.forEach(viewport => {
      if (viewport.dataset.mateViewport === undefined &&
          !viewport.dataset.mateViewportCreated) {
        viewport.dataset.mateViewport = viewport.getAttribute('content') || '';
      }
      viewport.setAttribute(
        'content', 'width=' + viewportWidth + ', user-scalable=yes');
    });
  } else {
    var meta = document.createElement('meta');
    meta.name = "viewport";
    meta.content = 'width=' + viewportWidth + ', user-scalable=yes';
    meta.dataset.mateViewportCreated = '1';
    (document.head || document.documentElement).appendChild(meta);
  }
})();
"""

    /** Restores ERP's inline `padding-top` clearance under the fixed navbar in compact mode. */
    private const val KEEP_HEADER_SPACE = """
(function() {
  const nav = document.querySelector('nav.fixed-top');
  if (!nav || !document.body) return;
  if (document.body.dataset.mateHeaderSpace === undefined) {
    const value = document.body.style.getPropertyValue('padding-top');
    document.body.dataset.mateHeaderSpace = value
      ? value + '|' + document.body.style.getPropertyPriority('padding-top')
      : '';
  }
  document.body.style.setProperty('padding-top', nav.offsetHeight + 'px', 'important');
})();
"""

    private fun compactSpacing(padding: Int) = """
(function() {
  const existing = document.getElementById('custom-spacing-style');
  if (existing && existing.dataset.mateStyle) return;
  if (document.getElementById('mate-custom-spacing-style')) return;
  if (existing) {
    existing.dataset.mateDisabled = existing.disabled ? '1' : '0';
    existing.disabled = true;
  }
    const style = document.createElement('style');
    style.id = existing ? 'mate-custom-spacing-style' : 'custom-spacing-style';
    style.dataset.mateStyle = '1';
    style.textContent = `
      * {
        margin: 0 !important;
        padding: 0 !important;
        box-sizing: border-box !important;
      }

      body {
        padding: ${padding}px !important;
        margin: 0 !important;
      }

      table {
        border-spacing: 0 !important;
        border-collapse: collapse !important;
        width: 100% !important;
        margin: ${padding}px !important;
      }

      td, th {
        padding: ${padding + 4}px !important;
      }

      .card {
        margin: ${padding}px !important;
        padding: ${padding}px !important;
        border-radius: 0 !important;
      }

      .container, .container-fluid {
        padding: ${padding}px !important;
        margin: ${padding}px !important;
        width: 100% !important;
        max-width: 100% !important;
      }

      div[style*="padding"], div[style*="margin"] {
        padding: ${padding}px !important;
        margin: ${padding}px !important;
      }

      button[data-bs-target="#expandedSideBar"] {
        padding: 10px 14px !important;
        border: none !important;
        border-radius: 6px !important;
        transition: all 0.3s ease !important;
        cursor: pointer !important;
      }
    `;

    (document.head || document.documentElement).appendChild(style);
})();
"""

    internal fun jsStringLiteral(value: String): String = buildString(value.length + 2) {
        append('"')
        for (ch in value) {
            when (ch) {
                '"' -> append("\\\"")
                '\\' -> append("\\\\")
                '/' -> append("\\/")
                '\b' -> append("\\b")
                '\u000C' -> append("\\f")
                '\n' -> append("\\n")
                '\r' -> append("\\r")
                '\t' -> append("\\t")
                '\u2028' -> append("\\u2028")
                '\u2029' -> append("\\u2029")
                else -> if (ch.code < 0x20) {
                    append("\\u")
                    append(ch.code.toString(16).padStart(4, '0'))
                } else {
                    append(ch)
                }
            }
        }
        append('"')
    }
}
