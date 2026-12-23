pub struct Folder {
    pub name: &'static str,
    pub children: &'static [Folder],
}

const fn leaf(name: &'static str) -> Folder {
    Folder {
        name,
        children: &[],
    }
}

const fn node(name: &'static str, children: &'static [Folder]) -> Folder {
    Folder { name, children }
}

pub const CASE_NOTES: &str = "Case Notes";
pub const LEGAL_MEMO: &[&str] = &[
    "Services",
    "Legal",
    "Family and matrimonial law",
    "Legal memo",
];
pub const STRATEGY_NOTES: &[&str] = &[
    "Services",
    "Legal",
    "Family and matrimonial law",
    "Strategy notes",
];

pub const NEW_CASE_FOLDERS: &[Folder] = &[
    leaf(CASE_NOTES),
    node(
        "Client Communications",
        &[
            leaf("Emails"),
            leaf("Letters or correspondence"),
            leaf("Other communications"),
            leaf("Text messages"),
        ],
    ),
    node(
        "Closing",
        &[
            leaf("Closing note and case closing summary"),
            leaf("Final correspondence"),
            leaf("Final documents"),
        ],
    ),
    node(
        "Intake",
        &[
            leaf("Intake summary"),
            leaf("Service agreement and application"),
            leaf("Video interview recording"),
        ],
    ),
    node(
        "Other documents",
        &[leaf("Miscellaneous and uncategorized")],
    ),
    node(
        "Services",
        &[
            node(
                "Career Building",
                &[
                    leaf("Career resources"),
                    leaf("Education and training"),
                    leaf("Employment"),
                    leaf("Job applications and opportunities"),
                    leaf("Other career-building records"),
                    leaf("Referrals"),
                    leaf("Résumé"),
                ],
            ),
            node(
                "Legal",
                &[
                    node(
                        "Family and matrimonial law",
                        &[
                            leaf("ACS or CPS records"),
                            leaf("Attorney and AFC documents"),
                            node(
                                "Court documents",
                                &[
                                    leaf("Court orders"),
                                    leaf("Court transcripts"),
                                    node(
                                        "Petitions and Motions",
                                        &[
                                            leaf("Emergency OTSCs"),
                                            leaf("Motions"),
                                            leaf("Order to Show Causes"),
                                            leaf("Petitions"),
                                        ],
                                    ),
                                ],
                            ),
                            leaf("Evidence and exhibits"),
                            leaf("Financial records"),
                            leaf("Hospital and medical records"),
                            leaf("Legal memo"),
                            leaf("Mental health evaluations"),
                            leaf("Other legal documents"),
                            leaf("Other relevant documents"),
                            leaf("Police reports"),
                            leaf("Strategy notes"),
                        ],
                    ),
                    node(
                        "Immigration law",
                        &[
                            leaf("Applications and forms"),
                            leaf("Identity and civil documents"),
                            leaf("Notices and correspondence"),
                            leaf("Other immigration documents"),
                            leaf("Referrals and follow up"),
                            leaf("Supporting documents"),
                        ],
                    ),
                ],
            ),
            node(
                "Social Services",
                &[
                    leaf("Benefits or public assistance"),
                    leaf("Financial assistance"),
                    leaf("Housing"),
                    leaf("Mental Health and support services"),
                    leaf("Other social-service records"),
                    leaf("Referrals"),
                ],
            ),
            node(
                "Supervised Visitation & Safe Exchange",
                &[
                    leaf("Communications and follow up"),
                    leaf("Flyers"),
                    leaf("Incident reports"),
                    leaf("Intake and safety planning"),
                    leaf("Other program documents"),
                    leaf("Scheduling and attendance"),
                    leaf("Service agreements and consents"),
                    node(
                        "Supervised visitation records",
                        &[leaf("Safe exchange records")],
                    ),
                ],
            ),
        ],
    ),
];

pub const LEGACY_FOLDERS: &[&str] = &[
    "Intake/Service Agreement",
    "Intake/Prospective Client Application",
    "Intake/Intake Summary",
    "Intake/Zoom Video",
    "Intake/Legal Memo",
    "Social Services",
    "Strategy Notes",
    "Client Emails and Text Messages",
    "Supporting Documents",
    "Supporting Documents/Court Orders",
    "Supporting Documents/Petitions and Motions",
    "Supporting Documents/Orders of Protection",
    "Supporting Documents/Police Reports",
    "Supporting Documents/Other",
];

pub fn legacy_folders_for(path: &str) -> &'static [&'static str] {
    let is = |segments: &[&str]| segments.join("/").eq_ignore_ascii_case(path);
    if is(&["Services", "Legal"]) {
        &["Supporting Documents", "Strategy Notes"]
    } else if is(&["Client Communications"]) {
        &["Client Emails and Text Messages"]
    } else if is(&["Services", "Social Services"]) {
        &["Social Services"]
    } else if is(STRATEGY_NOTES) {
        &["Strategy Notes"]
    } else if is(LEGAL_MEMO) {
        &["Intake/Legal Memo"]
    } else {
        &[]
    }
}

pub fn folder_paths(folders: &[Folder]) -> Vec<Vec<&'static str>> {
    fn walk(folders: &[Folder], prefix: &[&'static str], out: &mut Vec<Vec<&'static str>>) {
        for folder in folders {
            let mut path = prefix.to_vec();
            path.push(folder.name);
            out.push(path.clone());
            walk(folder.children, &path, out);
        }
    }
    let mut out = Vec::new();
    walk(folders, &[], &mut out);
    out
}

const FAMILY_LAW: &[&str] = &["Services", "Legal", "Family and matrimonial law"];
const COURT_DOCUMENTS: &[&str] = &[
    "Services",
    "Legal",
    "Family and matrimonial law",
    "Court documents",
];
const PETITIONS_AND_MOTIONS: &[&str] = &[
    "Services",
    "Legal",
    "Family and matrimonial law",
    "Court documents",
    "Petitions and Motions",
];
const IMMIGRATION: &[&str] = &["Services", "Legal", "Immigration law"];
const CAREER: &[&str] = &["Services", "Career Building"];
const SOCIAL_SERVICES: &[&str] = &["Services", "Social Services"];
const OTHER: &[&str] = &["Other documents"];

pub struct UploadCategory {
    pub parent: &'static [&'static str],
    pub name: &'static str,
}

const fn category(parent: &'static [&'static str], name: &'static str) -> UploadCategory {
    UploadCategory { parent, name }
}

pub const CLIENT_UPLOAD_CATEGORIES: &[UploadCategory] = &[
    category(COURT_DOCUMENTS, "Court orders"),
    category(COURT_DOCUMENTS, "Court transcripts"),
    category(PETITIONS_AND_MOTIONS, "Emergency OTSCs"),
    category(PETITIONS_AND_MOTIONS, "Motions"),
    category(PETITIONS_AND_MOTIONS, "Order to Show Causes"),
    category(PETITIONS_AND_MOTIONS, "Petitions"),
    category(FAMILY_LAW, "ACS or CPS records"),
    category(FAMILY_LAW, "Attorney and AFC documents"),
    category(FAMILY_LAW, "Evidence and exhibits"),
    category(FAMILY_LAW, "Financial records"),
    category(FAMILY_LAW, "Hospital and medical records"),
    category(FAMILY_LAW, "Mental health evaluations"),
    category(FAMILY_LAW, "Police reports"),
    category(FAMILY_LAW, "Other legal documents"),
    category(IMMIGRATION, "Applications and forms"),
    category(IMMIGRATION, "Identity and civil documents"),
    category(IMMIGRATION, "Notices and correspondence"),
    category(IMMIGRATION, "Supporting documents"),
    category(IMMIGRATION, "Other immigration documents"),
    category(SOCIAL_SERVICES, "Benefits or public assistance"),
    category(SOCIAL_SERVICES, "Financial assistance"),
    category(SOCIAL_SERVICES, "Housing"),
    category(SOCIAL_SERVICES, "Mental Health and support services"),
    category(SOCIAL_SERVICES, "Other social-service records"),
    category(CAREER, "Résumé"),
    category(CAREER, "Education and training"),
    category(CAREER, "Employment"),
    category(CAREER, "Job applications and opportunities"),
    category(CAREER, "Other career-building records"),
    category(OTHER, "Miscellaneous and uncategorized"),
];

impl UploadCategory {
    pub fn path(&self) -> String {
        let mut segments = self.parent.to_vec();
        segments.push(self.name);
        segments.join("/")
    }

    pub fn group(&self) -> String {
        self.parent
            .iter()
            .filter(|segment| **segment != "Services")
            .copied()
            .collect::<Vec<_>>()
            .join(" › ")
    }
}

pub fn upload_category(path: &str) -> Option<&'static UploadCategory> {
    CLIENT_UPLOAD_CATEGORIES
        .iter()
        .find(|category| category.path() == path)
}
