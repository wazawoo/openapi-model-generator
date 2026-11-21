use openapiv3::{Operation, Parameter, ReferenceOr};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum ModelType {
    Struct(Model),
    Union(UnionModel),             // oneOf/anyOf -> enum
    Composition(CompositionModel), // allOf
    Enum(EnumModel),               // enum values -> enum
    TypeAlias(TypeAliasModel),     // x-rust-type -> type alias
}

impl ModelType {
    pub fn name(&self) -> &str {
        match self {
            ModelType::Struct(m) => &m.name,
            ModelType::Enum(e) => &e.name,
            ModelType::Union(u) => &u.name,
            ModelType::Composition(c) => &c.name,
            ModelType::TypeAlias(t) => &t.name,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Model {
    pub name: String,
    pub fields: Vec<Field>,
    pub custom_attrs: Option<Vec<String>>,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub field_type: String,
    pub format: String,
    pub is_required: bool,
    pub is_nullable: bool,
    pub is_array_ref: bool,
    pub description: Option<String>,
}

impl Field {
    /// Returns true if this field should be flattened (for additionalProperties)
    pub fn should_flatten(&self) -> bool {
        self.name == "additional_properties"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnionModel {
    pub name: String,
    pub variants: Vec<UnionVariant>,
    pub union_type: UnionType,
    pub custom_attrs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum UnionType {
    OneOf,
    AnyOf,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UnionVariant {
    pub name: String,
    pub fields: Vec<Field>,
    pub primitive_type: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CompositionModel {
    pub name: String,
    pub all_fields: Vec<Field>,
    pub custom_attrs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RequestModel {
    pub name: String,
    pub content_type: String,
    pub schema: String,
    pub is_required: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseModel {
    pub name: String,
    pub status_code: String,
    pub content_type: String,
    pub schema: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RouteModel {
    /// `/blah/wow/{ohMy}/{lookAtMe}`
    pub path: String,
    /// Replacement name in case `operation.operation_id.is_none()`
    pub backup_name: String,
    /// `GET`, etc
    pub method: String,
    /// all params: path, query, header, and cookie
    pub params: Vec<openapiv3::Parameter>,
    pub summary: String,
    pub description: String,
    pub response_schema: String,
}

impl RouteModel {
    pub fn new(
        path: String,
        backup_name: String,
        method: String,
        response_schema: String,
        op: &Operation,
    ) -> RouteModel {
        let mut params: Vec<Parameter> = vec![];
        let mut format_path = "".to_string();
        let mut in_param = false;
        let mut current_param = "".to_string();
        for ch in path.chars() {
            match ch {
                '{' => {
                    in_param = true;
                    current_param = "".to_string();
                    format_path.push(ch);
                }
                '}' => {
                    in_param = false;
                    format_path.push(ch);
                }
                _ => {
                    if in_param {
                        current_param.push(ch);
                    } else {
                        format_path.push(ch);
                    }
                }
            }
        }

        for param in op.parameters.clone() {
            if let ReferenceOr::Item(param) = param {
                params.push(param);
            }
        }

        dbg!(&response_schema);

        return RouteModel {
            path: path.to_string(),
            backup_name,
            method,
            params,
            response_schema,
            summary: op.summary.clone().unwrap_or("NO SUMMARY".to_string()),
            description: op
                .description
                .clone()
                .unwrap_or("NO DESCRIPTION".to_string()),
        };
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnumModel {
    pub name: String,
    pub variants: Vec<String>,
    pub description: Option<String>,
    pub custom_attrs: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TypeAliasModel {
    pub name: String,
    pub target_type: String,
    pub description: Option<String>,
    pub custom_attrs: Option<Vec<String>>,
}
