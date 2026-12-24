ALTER TABLE case_contacts DROP CONSTRAINT case_contacts_role_check;
ALTER TABLE case_contacts ADD CONSTRAINT case_contacts_role_check CHECK (role IN (
    'client', 'family', 'referrer', 'household_member', 'emergency_contact', 'attorney',
    'opposing_party', 'caseworker', 'provider_contact',
    'court_professional', 'other'
));
