-- NULL only for legacy submitted intakes with no client now or in their People history.
ALTER TABLE cases ADD COLUMN intake_people_catchup_at TIMESTAMPTZ;

UPDATE cases c
SET intake_people_catchup_at = now()
WHERE NOT EXISTS (
        SELECT 1 FROM case_properties done
        WHERE done.case_id = c.id
          AND done.section = 'Questionnaire: General intake'
          AND done.visibility = 'volunteer_only'
          AND done.key = 'Questionnaire completed'
          AND done.value = 'Yes'
    )
   OR EXISTS (
        SELECT 1 FROM case_contacts cc JOIN contacts ct ON ct.id = cc.contact_id
        WHERE cc.case_id = c.id
          AND (cc.role = 'client'
               OR cc.added_by = 'Intake catch-up'
               OR ct.source = 'Case intake'
               OR 'client' = ANY (ct.types))
    )
   OR EXISTS (
        SELECT 1 FROM audit_log a
        WHERE a.entity_type = 'case' AND a.entity_id = c.id
          AND (a.actor = 'Intake catch-up'
               OR (a.field = 'case contact' AND a.new_value LIKE '% as client'))
    );

ALTER TABLE cases ALTER COLUMN intake_people_catchup_at SET DEFAULT now();
