//! Real-shape attendance fixtures: both structures verified in the
//! 22 Dec 2026 real checks (docs/REAL-STRUCTURE-ANALYSIS-22DEC.md),
//! with invented subject/faculty names and per-subject counts. The
//! summary figures (130 / 116 / 14 / 0 / 89.23%) are the verified
//! Semester III figures; per-subject counts are invented to sum to
//! them. No name/PRN, no credentials, no payment surface — but the
//! summary aggregate itself is a real student's, so treat this
//! fixture as personal data when deciding where it may be shared.
//!
//! Shape B (Student Attendance Details page): a 5x2 label/value
//! summary block (`Total Classes` / `Present` / `Absent` / `OD` /
//! `Total Attendance (%)`), then the subject table inside the
//! ASP.NET ListView `lvAttendanceDetails` with eight columns —
//! `Course Code` (the `lnkccode` link cell), `Course Name`,
//! `Subject Type`, `Total Classes`, `Total Present`, `Total Absent`,
//! `Total OD`, `Total Attendance(%)` (no space before the
//! parenthesis, unlike the summary label). The seven course codes
//! and the `ENVORONMENTAL SCIENCE` spelling are this shape's own
//! (the spelling is the ERP's, kept verbatim — never "corrected").
//!
//! Shape A (Student Complete Detail → Attendance Details tab):
//! Attendance Type radios [Semester checked | Session], Semester
//! combobox `III`, summary label/value `Total Classes` / `Present` /
//! `Absent` / `OD` / `%`, then the nine-column subject table
//! `Course Code` (link cell) | `Course Name` | `Component` |
//! `Course Type` | `Faculty Name` | `Total Classes` | `Present` |
//! `Absent` | `%` — no per-subject OD column. Headers and summary
//! are exact; the summary block geometry, control ids, codes,
//! Component/Course Type/Faculty values are invented (their real
//! markup/vocabularies are unverified).

/// Full Shape B page: summary block + 7-subject table.
pub const REAL_ATTENDANCE_HTML: &str = r#"<!DOCTYPE html>
<html><head><title>Student Complete Detail</title></head>
<body>
<form method="post" action="./StudentCompleteDetail.aspx" id="form1">
<div id="ctl00_ContentPlaceHolder1_pnlAttendance">
  <table id="ctl00_ContentPlaceHolder1_tblSummary" class="table">
    <tr><td>Total Classes</td><td>130</td></tr>
    <tr><td>Present</td><td>116</td></tr>
    <tr><td>Absent</td><td>14</td></tr>
    <tr><td>OD</td><td>0</td></tr>
    <tr><td>Total Attendance (%)</td><td>89.23</td></tr>
  </table>
  <div id="ctl00_ContentPlaceHolder1_lvAttendanceDetails">
    <table class="table table-bordered">
      <tr>
        <th>Course Code</th><th>Course Name</th><th>Subject Type</th>
        <th>Total Classes</th><th>Total Present</th><th>Total Absent</th>
        <th>Total OD</th><th>Total Attendance(%)</th>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl0_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl0$lnkccode','')">2301286T</a></td>
        <td>Sample Mathematics</td><td>Theory</td>
        <td>20</td><td>18</td><td>2</td><td>0</td><td>90</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl1_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl1$lnkccode','')">2301287T</a></td>
        <td>ENVORONMENTAL SCIENCE</td><td>Theory</td>
        <td>20</td><td>17</td><td>3</td><td>0</td><td>85</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl2_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl2$lnkccode','')">2310212T</a></td>
        <td>Sample Programming</td><td>Theory</td>
        <td>18</td><td>16</td><td>2</td><td>0</td><td>88.89</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl3_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl3$lnkccode','')">2310214L</a></td>
        <td>Sample Programming Lab</td><td>Lab</td>
        <td>12</td><td>12</td><td>0</td><td>0</td><td>100</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl4_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl4$lnkccode','')">2310218L</a></td>
        <td>Sample Physics Lab</td><td>Lab</td>
        <td>12</td><td>11</td><td>1</td><td>0</td><td>91.67</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl5_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl5$lnkccode','')">2310218T</a></td>
        <td>Sample Physics</td><td>Theory</td>
        <td>22</td><td>20</td><td>2</td><td>0</td><td>90.91</td>
      </tr>
      <tr>
        <td><a id="ctl00_ContentPlaceHolder1_lvAttendanceDetails_ctrl6_lnkccode" href="javascript:__doPostBack('ctl00$ContentPlaceHolder1$lvAttendanceDetails$ctrl6$lnkccode','')">2310261L</a></td>
        <td>Sample Workshop Lab</td><td>Lab</td>
        <td>26</td><td>22</td><td>4</td><td>0</td><td>84.62</td>
      </tr>
    </table>
  </div>
</div>
</form>
</body></html>"#;

/// The Shape B summary block, for building variant subject tables
/// (reordered / missing-column / empty) in tests.
pub const REAL_SUMMARY_HTML: &str = r#"<table id="ctl00_ContentPlaceHolder1_tblSummary">
    <tr><td>Total Classes</td><td>130</td></tr>
    <tr><td>Present</td><td>116</td></tr>
    <tr><td>Absent</td><td>14</td></tr>
    <tr><td>OD</td><td>0</td></tr>
    <tr><td>Total Attendance (%)</td><td>89.23</td></tr>
  </table>"#;

/// Full Shape A page: controls + summary + 7-row subject table.
/// Per-subject OD is absent by design; `classes_od` must parse as
/// `None` for every row even though the summary OD is printed.
pub const REAL_ATTENDANCE_SHAPE_A_HTML: &str = r##"<!DOCTYPE html>
<html><head><title>Student Complete Detail</title></head>
<body>
<form method="post" action="./StudentCompleteDetail.aspx" id="form1">
<div id="ctl00_ContentPlaceHolder1_pnlAttendance">
  <span>Attendance Type</span>
  <input type="radio" name="attendanceType" value="Semester" checked>Semester
  <input type="radio" name="attendanceType" value="Session">Session
  <span>Semester</span>
  <select name="semester"><option value="III" selected>III</option></select>
  <table id="ctl00_ContentPlaceHolder1_tblSummary" class="table">
    <tr><td>Total Classes</td><td>130</td></tr>
    <tr><td>Present</td><td>116</td></tr>
    <tr><td>Absent</td><td>14</td></tr>
    <tr><td>OD</td><td>0</td></tr>
    <tr><td>%</td><td>89.23</td></tr>
  </table>
  <table class="table table-bordered">
    <tr>
      <th>Course Code</th><th>Course Name</th><th>Component</th>
      <th>Course Type</th><th>Faculty Name</th><th>Total Classes</th>
      <th>Present</th><th>Absent</th><th>%</th>
    </tr>
    <tr>
      <td><a href="#">2301286T</a></td><td>Sample Mathematics</td>
      <td>Sample Component One</td><td>Sample Type One</td>
      <td>Sample Faculty One</td><td>20</td><td>18</td><td>2</td><td>90.00</td>
    </tr>
    <tr>
      <td><a href="#">2301287T</a></td><td>ENVORONMENTAL SCIENCE</td>
      <td>Sample Component One</td><td>Sample Type One</td>
      <td>Sample Faculty Two</td><td>20</td><td>17</td><td>3</td><td>85.00</td>
    </tr>
    <tr>
      <td><a href="#">2310212T</a></td><td>Sample Programming</td>
      <td>Sample Component One</td><td>Sample Type One</td>
      <td>Sample Faculty Three</td><td>18</td><td>16</td><td>2</td><td>88.89</td>
    </tr>
    <tr>
      <td><a href="#">2310214L</a></td><td>Sample Programming Lab</td>
      <td>Sample Component Two</td><td>Sample Type Two</td>
      <td>Sample Faculty Three</td><td>12</td><td>12</td><td>0</td><td>100.00</td>
    </tr>
    <tr>
      <td><a href="#">2310218L</a></td><td>Sample Physics Lab</td>
      <td>Sample Component Two</td><td>Sample Type Two</td>
      <td>Sample Faculty Four</td><td>12</td><td>11</td><td>1</td><td>91.67</td>
    </tr>
    <tr>
      <td><a href="#">2310218T</a></td><td>Sample Physics</td>
      <td>Sample Component One</td><td>Sample Type One</td>
      <td>Sample Faculty Four</td><td>22</td><td>20</td><td>2</td><td>90.91</td>
    </tr>
    <tr>
      <td><a href="#">2310261L</a></td><td>Sample Workshop Lab</td>
      <td>Sample Component Two</td><td>Sample Type Two</td>
      <td>Sample Faculty Five</td><td>26</td><td>22</td><td>4</td><td>84.62</td>
    </tr>
  </table>
</div>
</form>
</body></html>"##;

/// The Shape A summary block (`%` percent label), for building
/// variant Shape A subject tables in tests.
pub const REAL_SUMMARY_SHAPE_A_HTML: &str = r#"<table id="ctl00_ContentPlaceHolder1_tblSummary">
    <tr><td>Total Classes</td><td>130</td></tr>
    <tr><td>Present</td><td>116</td></tr>
    <tr><td>Absent</td><td>14</td></tr>
    <tr><td>OD</td><td>0</td></tr>
    <tr><td>%</td><td>89.23</td></tr>
  </table>"#;
