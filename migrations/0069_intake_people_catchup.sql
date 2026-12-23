-- NULL only for legacy submitted intakes with a current client, or no client in their People history.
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
   OR (NOT EXISTS (
            SELECT 1 FROM case_contacts cc WHERE cc.case_id = c.id AND cc.role = 'client'
        )
       AND (EXISTS (
                SELECT 1 FROM case_contacts cc
                WHERE cc.case_id = c.id AND cc.added_by = 'Intake catch-up'
            )
            OR EXISTS (
                SELECT 1 FROM audit_log a
                WHERE a.entity_type = 'case' AND a.entity_id = c.id
                  AND (a.actor = 'Intake catch-up'
                       OR (a.field = 'case contact'
                           AND (a.new_value LIKE '% as client' OR a.new_value = 'added (client)')))
            )
            OR EXISTS (
                SELECT 1 FROM contacts owner_ct JOIN users u ON u.id = owner_ct.user_id
                WHERE owner_ct.user_id = c.owner_id AND u.role = 'client'
                  AND (EXISTS (SELECT 1 FROM case_contacts cc
                               WHERE cc.case_id = c.id AND cc.contact_id = owner_ct.id)
                       OR EXISTS (SELECT 1 FROM audit_log a
                                  WHERE a.entity_type = 'case' AND a.entity_id = c.id
                                    AND a.field = 'case contact'
                                    AND a.new_value LIKE '% ' || owner_ct.id || ' as %'))
            )));

ALTER TABLE cases ALTER COLUMN intake_people_catchup_at SET DEFAULT now();
