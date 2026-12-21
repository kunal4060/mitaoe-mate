package mitaoemate.features.fees

/**
 * Read-only fee figures as the ERP Fees Details tab prints them (docs/SCREENS.md #18):
 * total / paid / balance / due, fee heads and instalments. Amounts are whole rupees.
 * [fine] renders only when the read page prints one; it is never fetched from a payment page.
 */
data class FeeHead(val name: String, val total: Long, val paid: Long) {
    val due: Long get() = total - paid
}

data class FeeInstalment(
    val label: String,
    val amount: Long,
    val dueDate: String,
    val paid: Boolean,
    val fine: Long? = null,
)

data class FeesData(
    val academicYear: String,
    val semester: String,
    val heads: List<FeeHead>,
    val instalments: List<FeeInstalment>,
    val previousYears: List<Pair<String, Long>>,
) {
    val total: Long get() = heads.sumOf { it.total }
    val paid: Long get() = heads.sumOf { it.paid }
    val balance: Long get() = total - paid
    val nextDue: FeeInstalment? get() = instalments.firstOrNull { !it.paid }
}

/**
 * Obviously fictional demo figures until the ERP parser lands: heads sum to the total,
 * paid instalments sum to the paid amount, and the balance is the last instalment.
 * Never presented as a real account's fees; the screen labels itself demo data.
 */
val mockFees = FeesData(
    academicYear = "2026–27",
    semester = "Semester 3",
    heads = listOf(
        FeeHead("Tuition fee", total = 150_000, paid = 100_000),
        FeeHead("Development fee", total = 20_000, paid = 15_000),
        FeeHead("Exam and other fees", total = 10_000, paid = 5_000),
    ),
    instalments = listOf(
        FeeInstalment("Instalment 1", amount = 70_000, dueDate = "15 Jul 2026", paid = true),
        FeeInstalment("Instalment 2", amount = 50_000, dueDate = "15 Oct 2026", paid = true),
        FeeInstalment("Instalment 3", amount = 60_000, dueDate = "15 Jan 2027", paid = false),
    ),
    previousYears = listOf("2025–26" to 172_000L),
)

/** Indian digit grouping: 180000 -> "₹1,80,000". */
internal fun rupees(amount: Long): String {
    val digits = amount.toString()
    if (digits.length <= 3) return "₹$digits"
    val tail = digits.takeLast(3)
    var head = digits.dropLast(3)
    val parts = mutableListOf<String>()
    while (head.length > 2) {
        parts.add(0, head.takeLast(2))
        head = head.dropLast(2)
    }
    if (head.isNotEmpty()) parts.add(0, head)
    return "₹" + (parts + tail).joinToString(",")
}
