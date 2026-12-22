package mitaoemate.features.profile

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue
import mitaoemate.core.ContactKind

class ContactLinkTest {
    @Test
    fun emailCannotSmuggleMailtoHeaders() {
        assertEquals("mailto:student@mitaoe.ac.in", contactLink(ContactKind.EMAIL, " student@mitaoe.ac.in "))
        // A crafted ERP value must not inject cc/body headers into the mailto.
        assertNull(contactLink(ContactKind.EMAIL, "a@b.ac.in?cc=evil@example.com"))
        assertNull(contactLink(ContactKind.EMAIL, "a@b.ac.in&body=hi"))
        assertNull(contactLink(ContactKind.EMAIL, "a b@c.ac.in"))
        assertNull(contactLink(ContactKind.EMAIL, "a@@b.ac.in"))
        assertNull(contactLink(ContactKind.EMAIL, "not-an-email"))
        assertNull(contactLink(ContactKind.EMAIL, ""))
        // Judged by the platform gate that opens it: these used to build a
        // tappable-looking link whose tap the gate then silently refused.
        assertNull(contactLink(ContactKind.EMAIL, "a@b..in"))
        assertNull(contactLink(ContactKind.EMAIL, "a@-b.in"))
        assertNull(contactLink(ContactKind.EMAIL, "a=b@c.ac.in"))
        assertNull(contactLink(ContactKind.EMAIL, "a@b.local"))
        assertNull(contactLink(ContactKind.EMAIL, "a%40b@c.ac.in"))
    }

    @Test
    fun phoneKeepsCountryCodeAndDropsExtension() {
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "+91 98765 43210"))
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "0091 98765 43210"))
        assertEquals("tel:09876543210", contactLink(ContactKind.PHONE, "098765 43210"))
        // The extension is not part of the number: merging it dials a wrong number.
        assertEquals("tel:+912024567890", contactLink(ContactKind.PHONE, "+91 20 2456 7890 ext 123"))
        assertNull(contactLink(ContactKind.PHONE, "123"))
        assertNull(contactLink(ContactKind.PHONE, ""))
        // Digits are never harvested out of arbitrary text, a buried '+'
        // is not punctuation, and "+00…" / a too-short 00-strip dial wrong.
        assertNull(contactLink(ContactKind.PHONE, "call 98765 or 43210"))
        assertNull(contactLink(ContactKind.PHONE, "91+9876543210"))
        assertNull(contactLink(ContactKind.PHONE, "+0091 98765 43210"))
        assertNull(contactLink(ContactKind.PHONE, "00123"))
        // No country code starts with 0: "+0…" / "00044…" dialled wrong
        // through a gate that only refuses "+00"/"00" spellings.
        assertNull(contactLink(ContactKind.PHONE, "+0 98765 43210"))
        assertNull(contactLink(ContactKind.PHONE, "00044 20 7946 0958"))
        assertEquals("tel:+442079460958", contactLink(ContactKind.PHONE, "0044 20 7946 0958"))
        // A trunk 0 kept after +91 dials nobody in international form.
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "+91 098765 43210"))
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "0091 098765 43210"))
        // Non-ASCII decimal digits (Devanagari) normalise to the ASCII
        // number the platform gate and wa.me actually accept.
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "+९१ ९८७६५ ४३२१०"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "९८७६५४३२१०"))
        // "(+91) …" and a glued "x123" extension are the same number ERP
        // prints elsewhere; both used to refuse the link outright.
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "(+91) 98765 43210"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "(+91) 98765 43210"))
        assertEquals("tel:+919876543210", contactLink(ContactKind.PHONE, "+91 98765 43210x123"))
        assertEquals("tel:9876543210", contactLink(ContactKind.PHONE, "9876543210x9"))
    }

    @Test
    fun whatsAppNormalisesToCountryCodeForm() {
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "98765 43210"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "098765 43210"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "+91 98765 43210"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "0091 98765 43210"))
        assertNull(contactLink(ContactKind.WHATS_APP, "12345"))
        assertNull(contactLink(ContactKind.WHATS_APP, ""))
        // A bare short number has no country code for wa.me; an explicitly
        // international short one does.
        assertNull(contactLink(ContactKind.WHATS_APP, "1234567"))
        assertEquals("https://wa.me/6831234", contactLink(ContactKind.WHATS_APP, "+683 1234"))
        assertEquals("https://wa.me/919876543210", contactLink(ContactKind.WHATS_APP, "+91 098765 43210"))
        assertNull(contactLink(ContactKind.WHATS_APP, "+0091 98765 43210"))
        assertNull(contactLink(ContactKind.WHATS_APP, "call 9876543210"))
    }

    @Test
    fun passwordLabelsAreNeverShown() {
        // The Rust secret classifier has no password label; the UI guard is
        // what keeps a mentor/profile password masked and uncopyable.
        assertTrue(isPasswordLabel("Password"))
        assertTrue(isPasswordLabel("Mentor Password"))
        assertTrue(isPasswordLabel("MentorPassword"))
        assertTrue(isPasswordLabel("ERP passwd"))
        assertTrue(isPasswordLabel("OTP"))
        assertFalse(isPasswordLabel("Pin code"))
        assertFalse(isPasswordLabel("Pincode"))
        assertFalse(isPasswordLabel("Passport number"))
        assertFalse(isPasswordLabel("Mobile number"))
    }

    @Test
    fun secretRevealShowsRawNotDisplayCasedValue() {
        // Title-casing mangles an identifier's case; reveal and mask must
        // both come from raw, or the shown PAN is not the document's.
        assertEquals("ABCDE1234F", fieldShownValue("Abcde1234f", "ABCDE1234F", secret = true, revealed = true))
        assertEquals("••••••234F", fieldShownValue("Abcde1234f", "ABCDE1234F", secret = true, revealed = false))
        // Blank sides fall back instead of showing an empty row.
        assertEquals("ABCDE1234F", fieldShownValue("", "ABCDE1234F", secret = false, revealed = true))
        assertEquals("••••••234F", fieldShownValue("ABCDE1234F", "", secret = true, revealed = false))
        assertEquals("Andhra Pradesh", fieldShownValue("Andhra Pradesh", "ANDHRA PRADESH", secret = false, revealed = true))
    }

    @Test
    fun secretMaskHidesShortValuesAndCapsLength() {
        assertEquals("•••••", maskedSecret("12345"))
        assertEquals("••••••••", maskedSecret("12345678"))
        assertEquals("•••••6789", maskedSecret("123456789"))
        // A huge ERP value neither leaks its exact length nor blows up the row.
        assertEquals("••••••••9012", maskedSecret("1".repeat(10_000) + "9012"))
        assertEquals("", maskedSecret(""))
        // Cut by code point: a value ending in surrogate pairs must not
        // expose a lone half-surrogate, nor count units as characters.
        assertEquals("•••••😀😀😀😀", maskedSecret("12345😀😀😀😀"))
        assertEquals("•••••", maskedSecret("😀😀😀😀😀"))
    }
}
