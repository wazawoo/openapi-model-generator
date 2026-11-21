use std::sync::OnceLock;

use indexmap::IndexMap;
use openapiv3::{
    Operation, Parameter, ParameterData, ParameterSchemaOrContent, ReferenceOr, Schema, SchemaData,
    SchemaKind, StringType,
};

use crate::{
    Result,
    models::{
        CompositionModel, EnumModel, Model, ModelType, RequestModel, ResponseModel, RouteModel,
        TypeAliasModel, UnionModel, UnionType,
    },
};

bitflags::bitflags! {
    struct RequiredUses: u8 {
        const UUID = 0b00000001;
        const DATETIME = 0b00000010;
        const DATE = 0b00000100;
    }
}

static HDR: OnceLock<String> = OnceLock::new();

fn create_header() -> String {
    HDR.get_or_init(|| {
        format!(
            r#"
//!
//! Generated from an OAS specification by {}
//! 

"#,
            option_env!("CARGO_PKG_REPOSITORY").unwrap_or("unknown")
        )
    })
    .clone()
}

const RUST_RESERVED_KEYWORDS: &[&str] = &[
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "abstract", "become", "box", "do", "final", "macro", "override", "priv", "try",
    "typeof", "unsized", "virtual", "yield",
];

const EMPTY_RESPONSE_NAME: &str = "UnknownResponse";
const EMPTY_REQUEST_NAME: &str = "UnknownRequest";

fn is_reserved_word(string_to_check: &str) -> bool {
    RUST_RESERVED_KEYWORDS.contains(&string_to_check.to_lowercase().as_str())
}

fn generate_description_docs(
    description: &Option<String>,
    fallback_str: &str,
    indent: &str,
) -> String {
    let mut output = String::new();
    if let Some(desc) = description {
        for line in desc.lines() {
            output.push_str(&format!("{}/// {}\n", indent, line.trim()));
        }
    } else if !fallback_str.is_empty() {
        output.push_str(&format!("{}/// {}\n", indent, fallback_str));
    }

    output
}

fn to_snake_case(name: &str) -> String {
    let cleaned: String = name
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect();

    let mut snake = String::new();

    for (i, c) in cleaned.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i != 0 {
                snake.push('_');
            }
            snake.push(c.to_ascii_lowercase());
        } else {
            snake.push(c);
        }
    }
    snake = snake.replace("__", "_");

    if snake == "self" {
        snake.push('_');
    }

    if snake
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        snake = format!("_{snake}");
    }

    snake
}

/// Checks if custom attributes contain a derive attribute
fn has_custom_derive(custom_attrs: &Option<Vec<String>>) -> bool {
    if let Some(attrs) = custom_attrs {
        attrs
            .iter()
            .any(|attr| attr.trim().starts_with("#[derive("))
    } else {
        false
    }
}

/// Checks if custom attributes contain a serde attribute
fn has_custom_serde(custom_attrs: &Option<Vec<String>>) -> bool {
    if let Some(attrs) = custom_attrs {
        attrs.iter().any(|attr| attr.trim().starts_with("#[serde("))
    } else {
        false
    }
}

/// Generates custom attributes from x-rust-attrs
fn generate_custom_attrs(custom_attrs: &Option<Vec<String>>) -> String {
    if let Some(attrs) = custom_attrs {
        attrs
            .iter()
            .map(|attr| format!("{attr}\n"))
            .collect::<String>()
    } else {
        String::new()
    }
}

pub struct Generator {
    pub models: Vec<ModelType>,
    pub requests: Vec<RequestModel>,
    pub responses: Vec<ResponseModel>,
    pub routes: Vec<RouteModel>,
    pub models_to_skip: Vec<String>,
    pub type_name_replacements: IndexMap<String, String>,
}

impl Generator {
    pub fn generate_models(&self) -> Result<String> {
        // First, generate all model code to determine which imports are needed
        let mut models_code = String::new();
        let mut required_uses = RequiredUses::empty();

        for model_type in &self.models {
            match model_type {
                ModelType::Struct(model) => {
                    if self.models_to_skip.contains(&model.name) {
                        continue;
                    }
                    models_code.push_str(&self.generate_model(&model, &mut required_uses)?);
                }
                ModelType::Union(union) => {
                    models_code.push_str(&self.generate_union(&union)?);
                }
                ModelType::Composition(comp) => {
                    models_code.push_str(&self.generate_composition(&comp, &mut required_uses)?);
                }
                ModelType::Enum(enum_model) => {
                    models_code.push_str(&self.generate_enum(&enum_model)?);
                }
                ModelType::TypeAlias(type_alias) => {
                    if self.models_to_skip.contains(&type_alias.name) {
                        continue;
                    }
                    models_code.push_str(&self.generate_type_alias(&type_alias)?);
                }
            }
        }

        for request in &self.requests {
            models_code.push_str(&self.generate_request_model(&request)?);
        }

        for response in &self.responses {
            models_code.push_str(&self.generate_response_model(&response)?);
        }

        // Determine which imports are actually needed
        let needs_uuid = required_uses.contains(RequiredUses::UUID);
        let needs_datetime = required_uses.contains(RequiredUses::DATETIME);
        let needs_date = required_uses.contains(RequiredUses::DATE);

        // Build final output with only necessary imports
        let mut output = create_header();
        output.push_str("use serde::{Serialize, Deserialize};\n");

        if needs_uuid {
            output.push_str("use uuid::Uuid;\n");
        }

        if needs_datetime || needs_date {
            output.push_str("use chrono::{");
            let mut chrono_imports = Vec::new();
            if needs_datetime {
                chrono_imports.push("DateTime");
            }
            if needs_date {
                chrono_imports.push("NaiveDate");
            }
            if needs_datetime {
                chrono_imports.push("Utc");
            }
            output.push_str(&chrono_imports.join(", "));
            output.push_str("};\n");
        }

        output.push('\n');
        output.push_str(&models_code);

        Ok(output)
    }

    fn generate_model(&self, model: &Model, required_uses: &mut RequiredUses) -> Result<String> {
        let mut output = String::new();

        let model_type = if let Some(replacement) = self.type_name_replacements.get(&model.name) {
            replacement
        } else {
            &model.name
        };

        output.push_str(&generate_description_docs(
            &model.description,
            model_type,
            "",
        ));

        output.push_str(&generate_custom_attrs(&model.custom_attrs));

        // Only add default derive if custom_attrs doesn't already contain a derive directive
        if !has_custom_derive(&model.custom_attrs) {
            output.push_str("#[derive(Debug, Clone, Serialize, Deserialize)]\n");
        }

        output.push_str(&format!("pub struct {} {{\n", model_type));

        for field in &model.fields {
            let _field_type = match field.field_type.as_str() {
                "String" => "String",
                "f64" => "f64",
                "i64" => "i64",
                "bool" => "bool",
                "DateTime" => {
                    *required_uses |= RequiredUses::DATETIME;
                    "DateTime<Utc>"
                }
                "Date" => {
                    *required_uses |= RequiredUses::DATE;
                    "NaiveDate"
                }
                "Uuid" => {
                    *required_uses |= RequiredUses::UUID;
                    "Uuid"
                }
                _ => &field.field_type,
            };

            let field_type = if let Some(replacement) = self.type_name_replacements.get(_field_type)
            {
                replacement
            } else {
                _field_type
            };

            let mut lowercased_name = to_snake_case(field.name.as_str());
            if is_reserved_word(&lowercased_name) {
                lowercased_name = format!("r#{lowercased_name}")
            }

            // Add field description if present
            output.push_str(&generate_description_docs(&field.description, "", "    "));

            // Only add serde rename if the Rust field name differs from the original field name
            if lowercased_name != field.name {
                output.push_str(&format!("    #[serde(rename = \"{}\")]\n", field.name));
            }

            if field.should_flatten() {
                output.push_str("    #[serde(flatten)]\n");
            }

            // If field references an array, wrap it in Vec<>
            if field.is_array_ref {
                if field.is_required && !field.is_nullable {
                    output.push_str(&format!("    pub {lowercased_name}: Vec<{field_type}>,\n",));
                } else {
                    output.push_str(&format!(
                        "    pub {lowercased_name}: Option<Vec<{field_type}>>,\n",
                    ));
                }
            } else if field.is_required && !field.is_nullable {
                output.push_str(&format!("    pub {lowercased_name}: {field_type},\n",));
            } else {
                output.push_str(&format!(
                    "    pub {lowercased_name}: Option<{field_type}>,\n",
                ));
            }
        }

        output.push_str("}\n\n");
        Ok(output)
    }

    fn generate_request_model(&self, request: &RequestModel) -> Result<String> {
        let mut output = String::new();
        tracing::info!("Generating request model");
        tracing::info!("{:#?}", request);

        if request.name.is_empty() || request.name == EMPTY_REQUEST_NAME {
            return Ok(String::new());
        }

        output.push_str(&format!("/// {}\n", request.name));
        output.push_str("#[derive(Debug, Clone, Serialize)]\n");
        output.push_str(&format!("pub struct {} {{\n", request.name));
        output.push_str(&format!("    pub body: {},\n", request.schema));
        output.push_str("}\n");
        Ok(output)
    }

    fn generate_response_model(&self, response: &ResponseModel) -> Result<String> {
        if response.name.is_empty() || response.name == EMPTY_RESPONSE_NAME {
            return Ok(String::new());
        }

        let type_name = format!("{}{}", response.name, response.status_code);
        let response_type = self
            .type_name_replacements
            .get(&response.schema)
            .unwrap_or(&response.schema);

        let mut output = String::new();

        output.push_str(&generate_description_docs(
            &response.description,
            &type_name,
            "",
        ));

        output.push_str("#[derive(Debug, Clone, Deserialize)]\n");
        output.push_str(&format!("pub struct {type_name} {{\n"));
        output.push_str(&format!("    pub body: {},\n", response_type));
        output.push_str("}\n");

        Ok(output)
    }

    fn generate_union(&self, union: &UnionModel) -> Result<String> {
        let mut output = String::new();

        output.push_str(&format!(
            "/// {} ({})\n",
            union.name,
            match union.union_type {
                UnionType::OneOf => "oneOf",
                UnionType::AnyOf => "anyOf",
            }
        ));
        output.push_str(&generate_custom_attrs(&union.custom_attrs));

        // Only add default derive if custom_attrs doesn't already contain a derive
        if !has_custom_derive(&union.custom_attrs) {
            output.push_str("#[derive(Debug, Clone, Serialize, Deserialize)]\n");
        }

        // Only add default serde(untagged) if custom_attrs doesn't already contain a serde attribute
        if !has_custom_serde(&union.custom_attrs) {
            output.push_str("#[serde(untagged)]\n");
        }

        output.push_str(&format!("pub enum {} {{\n", union.name));

        for variant in &union.variants {
            match &variant.primitive_type {
                Some(t) => output.push_str(&format!("    {}({}),\n", variant.name, t)),
                None => output.push_str(&format!("    {}({}),\n", variant.name, variant.name)),
            }
        }

        output.push_str("}\n");
        Ok(output)
    }

    fn generate_composition(
        &self,
        comp: &CompositionModel,
        required_uses: &mut RequiredUses,
    ) -> Result<String> {
        let mut output = String::new();

        output.push_str(&format!("/// {} (allOf composition)\n", comp.name));
        output.push_str(&generate_custom_attrs(&comp.custom_attrs));

        // Only add default derive if custom_attrs doesn't already contain a derive
        if !has_custom_derive(&comp.custom_attrs) {
            output.push_str("#[derive(Debug, Clone, Serialize, Deserialize)]\n");
        }

        output.push_str(&format!("pub struct {} {{\n", comp.name));

        for field in &comp.all_fields {
            let field_type = match field.field_type.as_str() {
                "String" => "String",
                "f64" => "f64",
                "i64" => "i64",
                "bool" => "bool",
                "DateTime" => {
                    *required_uses |= RequiredUses::DATETIME;
                    "DateTime<Utc>"
                }
                "Date" => {
                    *required_uses |= RequiredUses::DATE;
                    "NaiveDate"
                }
                "Uuid" => {
                    *required_uses |= RequiredUses::UUID;
                    "Uuid"
                }
                _ => &field.field_type,
            };

            let mut lowercased_name = to_snake_case(field.name.as_str());
            if is_reserved_word(&lowercased_name) {
                lowercased_name = format!("r#{lowercased_name}");
            }

            // Only add serde rename if the Rust field name differs from the original field name
            if lowercased_name != field.name {
                output.push_str(&format!("    #[serde(rename = \"{}\")]\n", field.name));
            }

            // If field references an array, wrap it in Vec<>
            if field.is_array_ref {
                if field.is_required && !field.is_nullable {
                    output.push_str(&format!("    pub {lowercased_name}: Vec<{field_type}>,\n",));
                } else {
                    output.push_str(&format!(
                        "    pub {lowercased_name}: Option<Vec<{field_type}>>,\n",
                    ));
                }
            } else if field.is_required && !field.is_nullable {
                output.push_str(&format!("    pub {lowercased_name}: {field_type},\n",));
            } else {
                output.push_str(&format!(
                    "    pub {lowercased_name}: Option<{field_type}>,\n",
                ));
            }
        }

        output.push_str("}\n");
        Ok(output)
    }

    fn generate_enum(&self, enum_model: &EnumModel) -> Result<String> {
        let mut output = String::new();

        output.push_str(&generate_description_docs(
            &enum_model.description,
            &enum_model.name,
            "",
        ));

        output.push_str(&generate_custom_attrs(&enum_model.custom_attrs));

        // Only add default derive if custom_attrs doesn't already contain a derive
        if !has_custom_derive(&enum_model.custom_attrs) {
            output.push_str("#[derive(Debug, Clone, Serialize, Deserialize)]\n");
        }

        output.push_str(&format!("pub enum {} {{\n", enum_model.name));

        for (i, variant) in enum_model.variants.iter().enumerate() {
            let original = variant.clone();

            let mut rust_name = crate::parser::to_pascal_case(variant);

            let serde_rename = if is_reserved_word(&rust_name) {
                rust_name.push_str("Value");
                Some(original)
            } else if rust_name != original {
                Some(original)
            } else {
                None
            };

            if let Some(rename) = serde_rename {
                output.push_str(&format!("    #[serde(rename = \"{rename}\")]\n"));
            }

            if i + 1 == enum_model.variants.len() {
                output.push_str(&format!("    {rust_name}\n"));
            } else {
                output.push_str(&format!("    {rust_name},\n"));
            }
        }

        output.push_str("}\n");
        Ok(output)
    }

    fn generate_type_alias(&self, type_alias: &TypeAliasModel) -> Result<String> {
        let mut output = String::new();

        output.push_str(&generate_description_docs(
            &type_alias.description,
            &type_alias.name,
            "",
        ));

        output.push_str(&generate_custom_attrs(&type_alias.custom_attrs));
        output.push_str(&format!(
            "pub type {} = {};\n\n",
            type_alias.name, type_alias.target_type
        ));

        Ok(output)
    }

    pub fn generate_routes(&self) -> Result<String> {
        let mut routes_output = "".to_string();

        for route in &self.routes {
            let route_output = self.generate_route_model(&route)?;
            routes_output.push_str(&route_output);
        }

        // write fully clears the file, so i can only call it once
        let mut file_contents = "".to_string();

        // todo: -> input
        file_contents.push_str("use reqwest::Method;\n");
        file_contents.push_str("use reqwest::header::HeaderMap;\n");
        file_contents.push_str("use reqwest::header::HeaderName;\n");
        file_contents.push_str("use reqwest::header::HeaderValue;\n\n");
        file_contents.push_str("use crate::generated::models::*;\n");
        file_contents.push_str("use crate::bird_client::BirdRequest;\n\n");

        file_contents.push_str(&routes_output);
        Ok(file_contents)
    }

    pub fn generate_route_model(&self, route: &RouteModel) -> Result<String> {
        let mut route_output = String::new();

        let mut path_param_names: Vec<String> = vec![];
        let mut query_param_names: Vec<String> = vec![];
        let mut qp_required = IndexMap::<String, bool>::new();
        let mut param_descriptions = IndexMap::<String, String>::new();
        let mut header_names: Vec<String> = vec![];

        let mut format_path = "".to_string();
        let mut in_param = false;
        let mut current_param = "".to_string();
        for ch in route.path.chars() {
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

        for param in &route.params {
            param_descriptions.insert(
                param.clone().parameter_data().name.clone(),
                param
                    .clone()
                    .parameter_data()
                    .description
                    .clone()
                    .unwrap_or("XXXXX".to_string()),
            );

            // todo: required for query and path? or are there only query?
            // also, header params..

            match param {
                openapiv3::Parameter::Query {
                    parameter_data,
                    allow_reserved: _,
                    style: _,
                    allow_empty_value: _,
                } => {
                    query_param_names.push(parameter_data.name.clone());
                    qp_required.insert(parameter_data.name.clone(), parameter_data.required);
                }
                openapiv3::Parameter::Header {
                    parameter_data,
                    style: _,
                } => {
                    header_names.push(parameter_data.name.clone());
                }
                openapiv3::Parameter::Path {
                    parameter_data,
                    style: _,
                } => {
                    path_param_names.push(parameter_data.name.clone());
                }
                openapiv3::Parameter::Cookie {
                    parameter_data: _,
                    style: _,
                } => {
                    todo!("not implemented")
                }
            }
        }

        let func_name = &route.backup_name;

        let response_type = self
            .type_name_replacements
            .get(&route.response_schema)
            .unwrap_or(&route.response_schema);

        //     path parameters, such as /users/{id}
        // query parameters, such as /users?role=admin
        // header parameters, such as X-MyHeader: Value
        // cookie parameters, which are passed in the Cookie header, such as Cookie: debug=0; csrftoken=BUSe35dohU3O1MZvDCU

        route_output.push_str(&format!("/// ## {}\n", route.summary));
        route_output.push_str(&format!(
            "/// {}\n",
            route.description.replace("\n", "\n/// ")
        ));
        // dont derive default. we don't want to miss any args when adjusting the subcommand args
        // route_output.push_str("#[derive(Default)]\n");
        route_output.push_str(&format!("pub struct {} {{\n", func_name));
        if !path_param_names.is_empty() {
            route_output.push_str(&format!("\t// path params: {:?} \n", path_param_names));
            for path_param_name in &path_param_names {
                if let Some(description) = param_descriptions.get(path_param_name)
                    && !description.is_empty()
                {
                    route_output.push_str(&format!("\t/// {}\n", description));
                }

                route_output.push_str(&format!(
                    "\tpub {}: String,\n",
                    to_snake_case(&path_param_name)
                ));
            }
        }
        if !query_param_names.is_empty() {
            route_output.push_str(&format!("\t// query params: {:?} \n", query_param_names));
            for query_param_name in &query_param_names {
                if let Some(description) = param_descriptions.get(query_param_name)
                    && !description.is_empty()
                {
                    route_output.push_str(&format!("\t/// {}\n", description));
                }

                if qp_required.get(query_param_name).is_some_and(|req| *req) {
                    route_output.push_str(&format!(
                        "\tpub {}: String,\n",
                        to_snake_case(&query_param_name)
                    ));
                } else {
                    route_output.push_str(&format!(
                        "\tpub {}: Option<String>,\n",
                        to_snake_case(&query_param_name)
                    ));
                }
            }
        }
        if !header_names.is_empty() {
            route_output.push_str(&format!("\t// headers: {:?} \n", header_names));
            for header_name in &header_names {
                route_output.push_str(&format!("\tpub {}: String,\n", to_snake_case(&header_name)));
            }
        }
        route_output.push_str("}\n");

        route_output.push_str(&format!("impl BirdRequest for {} {{\n", func_name));
        route_output.push_str(&format!("\ttype ResponseType = {};\n", response_type));
        route_output.push_str(&format!(
            "\tconst METHOD: Method = Method::{};\n",
            route.method
        ));

        // if res type is raw string, we need to decode differently
        if response_type == "String" {
            route_output.push_str("\tconst RETURNS_CSV: bool = true;\n");
        }

        let format_path_args_string = path_param_names
            .iter()
            .map(|param| format!("self.{}", to_snake_case(param)))
            .collect::<Vec<String>>()
            .join(", ");

        // path()
        route_output.push_str(&format!("\tfn path(&self) -> String {{\n"));
        if query_param_names.is_empty() {
            if format_path_args_string.is_empty() {
                route_output.push_str(&format!("\t\t\"{}\".to_string()\n", format_path));
            } else {
                route_output.push_str(&format!(
                    "\t\tformat!(\"{}\", {})\n",
                    format_path, format_path_args_string
                ));
            }
        } else {
            if format_path_args_string.is_empty() {
                route_output.push_str(&format!("\t\tlet path = format!(\"{}\");\n", format_path));
            } else {
                route_output.push_str(&format!(
                    "\t\tlet path = format!(\"{}\", {});\n",
                    format_path, format_path_args_string
                ));
            }
            route_output.push_str(&format!(
                "\t\tlet mut query_params: Vec<String> = vec![];\n"
            ));
            for param_name in query_param_names.iter() {
                if qp_required.get(param_name).is_some_and(|req| *req) {
                    route_output.push_str(&format!(
                        "\t\tquery_params.push(format!(\"{}={{}}\", self.{}));\n",
                        param_name,
                        to_snake_case(param_name)
                    ));
                } else {
                    route_output.push_str(&format!("\t\tif let Some({}) = &self.{} {{ query_params.push(format!(\"{}={{}}\", {})); }}\n", to_snake_case(param_name), to_snake_case(param_name), param_name, to_snake_case(param_name)));
                }
            }
            route_output.push_str("\t\tlet mut query = query_params.join(\"&\");\n");
            route_output
                .push_str("\t\tif !query.is_empty() { query = format!(\"?{}\", query); }\n");
            route_output.push_str("\t\tformat!(\"{path}{query}\")\n");
        }
        route_output.push_str("\t}\n");

        // headers (if any)
        if !header_names.is_empty() {
            route_output.push_str("\tfn additional_headers(&self) -> HeaderMap {\n");
            route_output.push_str("\t\tlet mut map = HeaderMap::new();\n");
            for header_name in &header_names {
                route_output.push_str("\t\tif let (Ok(name), Ok(value)) = (\n");
                route_output.push_str(&format!(
                    "\t\t\tHeaderName::from_bytes(\"{}\".as_bytes()),\n",
                    header_name
                ));
                route_output.push_str(&format!(
                    "\t\t\tHeaderValue::from_str(&self.{})\n",
                    to_snake_case(&header_name)
                ));
                route_output.push_str("\t\t) {\n");
                route_output.push_str("\t\t\tmap.insert(name, value);\n");
                route_output.push_str("\t\t}\n");
            }
            route_output.push_str("\t\tmap\n");
            route_output.push_str("\t}\n");
        }
        route_output.push_str("}\n\n");
        Ok(route_output)
    }

    pub fn generate_rust_code(models: &[Model]) -> Result<String> {
        let mut code = create_header();

        code.push_str("use serde::{Serialize, Deserialize};\n");
        code.push_str("use uuid::Uuid;\n");
        code.push_str("use chrono::{DateTime, NaiveDate, Utc};\n\n");

        for model in models {
            code.push_str(&format!("/// {}\n", model.name));
            code.push_str("#[derive(Debug, Clone, Serialize, Deserialize)]\n");
            code.push_str(&format!("pub struct {} {{\n", model.name));

            for field in &model.fields {
                let field_type = match field.field_type.as_str() {
                    "String" => "String",
                    "f64" => "f64",
                    "i64" => "i64",
                    "bool" => "bool",
                    "DateTime" => "DateTime<Utc>",
                    "Date" => "NaiveDate",
                    "Uuid" => "Uuid",
                    _ => &field.field_type,
                };

                let mut lowercased_name = to_snake_case(field.name.as_str());
                if is_reserved_word(&lowercased_name) {
                    lowercased_name = format!("r#{lowercased_name}")
                }

                // Only add serde rename if the Rust field name differs from the original field name
                if lowercased_name != field.name {
                    code.push_str(&format!("    #[serde(rename = \"{}\")]\n", field.name));
                }

                if field.is_required {
                    code.push_str(&format!("    pub {lowercased_name}: {field_type},\n",));
                } else {
                    code.push_str(&format!(
                        "    pub {lowercased_name}: Option<{field_type}>,\n",
                    ));
                }
            }

            code.push_str("}\n\n");
        }

        Ok(code)
    }

    pub fn generate_lib(&self) -> Result<String> {
        let mut code = create_header();
        code.push_str("pub mod models;\n");
        code.push_str("pub mod routes;\n");
        code.push_str("pub mod tests;\n");

        Ok(code)
    }

    pub fn generate_tests(&self) -> Result<String> {
        let mut code = "".to_string();

        // todo: -> input
        code.push_str("#[cfg(test)]\n");
        code.push_str("mod tests {\n");
        code.push_str("use log::info;\n");
        code.push_str("use crate::generated::routes::*;\n");
        code.push_str("use crate::bird_client::*;\n\n");

        for route in &self.routes {
            let test_output = &self.generate_test(route)?;
            code.push_str(&test_output);
        }

        code.push_str("}\n");
        Ok(code.to_string())
    }

    pub fn generate_test(&self, route: &RouteModel) -> Result<String> {
        let mut test_output = "".to_string();

        test_output.push_str("#[tokio::test]\n");
        test_output.push_str(&format!(
            "async fn test_{}() {{\n",
            to_snake_case(&route.backup_name)
        ));
        // todo: move to input
        test_output.push_str("\tlet client = BirdClient::new();\n");

        // todo: move to input
        let param_values: IndexMap<&str, &str> = IndexMap::from([
            ("region_code", "CA-BC"),
            ("parent_region_code", "CA"),
            ("lat", "49.2827"),
            ("lng", "-123.1207"),
            ("species_code", "baleag"),
            ("y", "2025"),
            ("m", "10"),
            ("d", "31"),
            ("sub_id", "S272331312"),
            ("region_type", "subnational1"),
            ("species_grouping", "merlin"),
            ("accept_language", "en"),
            ("loc_id", "L99381"),
            // my custom ones:
            ("max_results", "50"),
        ]);

        // request model
        let func_name = &route.backup_name;
        test_output.push_str(&format!("\tlet req = {} {{\n", func_name));
        for param in &route.params {
            match param.clone() {
                Parameter::Query {
                    parameter_data,
                    allow_reserved: _,
                    style: _,
                    allow_empty_value: _,
                } => {
                    // if !parameter_data.required {
                    //     continue;
                    // }
                }
                Parameter::Header {
                    parameter_data: _,
                    style: _,
                } => {
                    //todo
                }
                Parameter::Path {
                    parameter_data: _,
                    style: _,
                } => {
                    //todo
                }
                Parameter::Cookie {
                    parameter_data: _,
                    style: _,
                } => {
                    //todo
                    continue;
                }
            }

            let rust_name = to_snake_case(&param.clone().parameter_data().name);
            let param_value = param_values.get(rust_name.as_str()).map_or("???", |v| v);
            test_output.push_str(&format!(
                "\t\t{}: \"{}\".to_string(),\n",
                rust_name,
                param_value
            ));
        }
        test_output.push_str("\t\t..Default::default()\n");
        test_output.push_str(&format!("\t}};\n"));

        test_output.push_str("\tmatch client.do_request(&req).await {\n");
        test_output.push_str("\t\tOk(_) => { info!(\"✅ {}\", req.path()); },\n");
        test_output.push_str("\t\tErr(e) => { panic!(\"❌ {}: {}\", req.path(), e); }\n");
        test_output.push_str(&format!("\t}};\n"));

        test_output.push_str("}\n\n");
        Ok(test_output)
    }

    pub fn generate_readme(&self) -> Result<String> {

        let mut code = "```\n".to_string();
        code.push_str(&create_header());
        code.push_str("```\n");

        code.push_str("# Routes\n");
        code.push_str("| route | response type |\n");
        code.push_str("| --- | --- |\n");
        for route in &self.routes {
            let replacement_schema = &self
                .type_name_replacements
                .get(&route.response_schema)
                .map_or("", |v| v);
            code.push_str(&format!(
                "| `[{}] {}` | `{}` |\n",
                route.method, route.path, &replacement_schema
            ));
        }

        code.push_str("# Replacements and Omissions\n");
        code.push_str("*Route list above is after these skips and replacements*\n");
        code.push_str("## Models to skip during generation\n");
        for model in &self.models_to_skip {
            code.push_str(&format!("- `{}`\n", model));
        }
        code.push_str("## Models type replacements\n");
        code.push_str("| old | -> | new |\n");
        code.push_str("| --- | --- | --- |\n");

        for (from, to) in &self.type_name_replacements {
            code.push_str(&format!("| `{}` | -> | `{}` |\n", from, to));
        }

        Ok(code)
    }
}
