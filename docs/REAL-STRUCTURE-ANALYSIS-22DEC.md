# MITAOE ERP — Real Structure Analysis (22 Dec 2026)

Read-only login (ek attempt, manual captcha, secure password). Kuch submit/change/pay nahi.
Personal details record nahi ki gayi. Ye parser ko asli HTML se match karne ke liye hai — assumption nahi, dekha hua structure hai.

## Dashboard
Widgets order: Institute Details (label/value), Attendance 89.23%, Assignments 0,
Announcement 0, Notifications "No records to display", Today's Time Table,
Class Time Table, Attendance, Exam Time Table, Placement Details, Holiday Details, Notice/News.
Notice/News modal auto-open hota hai (iframe grid, no headers, 2 entries, 1 per page).
- Today's Time Table: headers [Slot | CCode], 0 rows (empty)
- Class Time Table: headers [Time | Day | Monday..Saturday], 7 time-slot rows, course codes bhare hain
- Attendance widget: headers [Subject | Lectures | %], 1 combined row
- Exam Time Table: headers [Exam Date | Slot | CCode | Course | Semester | Regular / Backlog], 4 rows, Sem III Regular
- Placement Details: headers [Company Name | Scheduled Date | Salary / Stipend | Eligibility | Degree & Branch], 0 rows
- Holiday Details: table nahi, "No records to display"
- Notice/News: table nahi, 2 article blocks (date, title link, View Attachment link)

## Student Complete Detail — 11 tabs exact order
Personal Details | Parents Details | Fees Details | Course Registered |
Attendance Details | Address Details | Result Details | Previous Education |
Educational Gap | Internal Marks | Mentor-Mentee

### Attendance Details (Semester III)
Controls: Attendance Type radios [Semester checked | Session], Semester combobox = III.
Summary label/value block: Total Classes 130 | Present 116 | Absent 14 | OD 0 | % 89.23.
Main table headers exact: [Course Code | Course Name | Component | Course Type |
Faculty Name | Total Classes | Present | Absent | %] — 9 column, 7 rows,
pehli cell LINK (course code), % range 75.00–100.00.
NOTE: pehle wale check me headers alag mile the ([Course Code | Course Name |
Subject Type | Total Classes | Total Present | Total Absent | Total OD |
Total Attendance(%)]) — dono record rakho, parser dono shape sambhale, real page pe verify karo.

### Internal Marks (Session DECEMBER 2026)
Headers: [Show | SESSION NAME | COURSE NAME | Internal Mark], 9 rows,
pehli cell LINK (course code, "Show" ke neeche), summary nahi.
Marks: 15, 7, 25, 5, 14, 14, 5, 14, 14. Ek course name me "(Practical)".
NOTE: pehle check me marks 20–24 mile the alag page/shape pe — verify karo kaunsi
shape app use karega, dono record hain.

### Fees Details (read-only)
Headers: [Academic Year | Semester | Fees Type | Receipt Date | Receipt No |
Actual Fees | Paid | Fees Outstanding | Excess Fees | Cancelled], 6 rows,
Receipt No cell LINK, summary nahi, last row Outstanding 0.00, Cancelled NO sab pe.
NOTE: pehle check me columns [Applied/Paid/Excess/Outstanding] mile the — dono shape record.

### Course Registered (DECEMBER 2026)
Headers: [Course Code | Course Name | Course Credit | Semester | Section |
Course Status | Course Type | Exam Type | Registration Type], 13 rows,
pehli cell LINK, sab Sem III / Registered / Regular, credits 1–3, total 22.
"Registration Slip" button hai (click nahi kiya).

### Result Details
Pehle Semester/Year radios [I | II], table radio select ke baad aata hai.
Headers: [Show | Session | Section | Registered Courses | Failed Courses |
Registered Credits | Earned Credits | SGPA | CGPA | Result Date], 1 row/semester,
pehli cell KHALI (expand cell).
Sem I: 12 courses, 0 failed, 22/22 credits, SGPA/CGPA printed (values not recorded — personal).
Sem II: 12 courses, 0 failed, 22/22 credits, SGPA/CGPA printed (values not recorded — personal).

### Mentor-Mentee
Session combobox, headings [Counselling Details | Attendance Details], legend,
koi data table nahi, 0 rows — khaali hai.

## Menu structure
- Academic > Student Related (20 items): Online Payment | Payment History |
  My Time Table | Student Complete Detail | Apply for Bonafide Certificate |
  Apply for Exam Fees | Assignment Upload | Student Elective Registration |
  Student Attendance Details | Document Upload | Apply for Scholarship |
  Scholarship Registration | Student Course Registration | Student Course Feedback |
  Apply for Branch Change | Assignment Marks | Course Pre-Requisite |
  Exam Time Table | Syllabus Coverage Status | Hostel Leave Apply
  (section click seedha pehle child = Online Payment pe le jata hai — app ko menu
  label se navigate karna hai, payment page kabhi nahi kholna)
- Academic > FeedBack > Feedback Submission
- Academic > Attendance Management > OD Apply by Student (form, submit kabhi nahi bina order)
- Examination > Student Related: EXAM REGISTRATION | ADMIT CARD |
  Download Grade Card | Improvement Exam Registration | Student Exam TimeTable
- Administration > Grievance Redressal > Transaction

## Notices
Alag menu nahi. Dashboard Notice/News widget + auto modal hi hai.

## Exam Registration / Admit Card
- EXAM REGISTRATION: label/value header, Report button. Table headers
  [All | Course Code | Course Name | Credit | Course Type | Exam Type], 13 rows,
  pehli cell checked DISABLED checkbox, sab Regular. Already registered.
- ADMIT CARD: heading "Exam Hall Ticket". Headers [Session | Registration Type |
  Semester | Course | Exam Type | Download], 2 rows (Sem I, Sem III),
  Download cell LINK "Hall Ticket". Download nahi kiya.

## Parser patterns (dekhe hue, assumption nahi)
- Course code pehli cell me LINK: Attendance, Course Registered; "Show" ke neeche: Internal Marks
- Result "Show" cell khaali; Exam Registration pehli cell disabled checkbox
- Fees/Admit Card pehli cell text, link baad wale column me (Receipt No / Download)
- Empty states teen tarah ke: headers-only table, "No records to display" text,
  ya headings bina table ke
- URL session-encrypted, menu label se navigation
- Captcha: text captcha, 4 characters dekhe (DN3H, G9RU type), manual pehle, auto baad me
