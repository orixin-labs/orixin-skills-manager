use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLockfile {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dismissed: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_selected_agents: Option<Vec<String>>,
    #[serde(default)]
    pub skills: BTreeMap<String, SkillLockEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLockEntry {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub install_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub installed_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_folder_hash: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_type: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preserves_unknown_top_level_and_skill_fields_on_round_trip() {
        let input = r#"{
          "version": 3,
          "dismissed": {"one": true},
          "lastSelectedAgents": ["claude"],
          "futureTopLevel": {"flag": 7},
          "skills": {
            "sample": {
              "commit": "abc123",
              "installMode": "copy",
              "futureSkillField": ["kept"]
            }
          }
        }"#;

        let parsed: SkillLockfile = serde_json::from_str(input).expect("valid lockfile");
        let output = serde_json::to_value(parsed).expect("serializable lockfile");

        assert_eq!(output["version"], 3);
        assert_eq!(output["dismissed"]["one"], true);
        assert_eq!(output["lastSelectedAgents"][0], "claude");
        assert_eq!(output["futureTopLevel"]["flag"], 7);
        assert_eq!(output["skills"]["sample"]["futureSkillField"][0], "kept");
        assert_eq!(output["skills"]["sample"]["commit"], "abc123");
    }
}
