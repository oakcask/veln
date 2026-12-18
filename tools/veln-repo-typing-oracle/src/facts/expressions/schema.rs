use std::io::{self, Write};

use veln_ast::Expr;
use veln_sema::typing_oracle::observations::{Body, SchemaCallable, SchemaDirection, SchemaShape};

use super::super::terms::{atom, ty};

pub(super) fn write_schema(out: &mut impl Write, e: &Expr, b: &Body) -> io::Result<()> {
    let key = e.node_id;
    let id = key.as_u32();
    if let Some(callable) = b.schema_callables.get(&key) {
        match callable {
            SchemaCallable::Codec {
                identity,
                direction,
                binary,
                record,
            } => {
                let format = if *binary { "binary" } else { "neutral" };
                let direction = match direction {
                    SchemaDirection::Decode => "decode",
                    SchemaDirection::DecodeStep => "step",
                    SchemaDirection::Encode => "encode",
                };
                writeln!(
                    out,
                    "fact(schema_callable({id},{},{direction},{format},{})).",
                    atom(identity),
                    ty(record)
                )?;
            }
            SchemaCallable::RefinementValidator {
                identity,
                erased,
                refined,
            } => writeln!(
                out,
                "fact(schema_callable({id},{},validate,neutral,refined_validate({},{}))).",
                atom(identity),
                ty(erased),
                ty(refined)
            )?,
        }
    }
    if let Some(reason) = b.schema_selection_failures.get(&id) {
        writeln!(out, "fact(schema_selection_failure({id},{reason})).")?;
    }
    if let Some(operation) = b.schema_operations.get(&key) {
        let shape = match &operation.shape {
            SchemaShape::BinaryDecode(record) => format!("binary_decode({})", ty(record)),
            SchemaShape::BinaryEncode(record) => format!("binary_encode({})", ty(record)),
            SchemaShape::NeutralEncode(record) => format!("neutral_encode({})", ty(record)),
            SchemaShape::Validate { erased, refined } => {
                format!("refined_validate({},{})", ty(erased), ty(refined))
            }
        };
        writeln!(
            out,
            "fact(schema_operation({id},{},{shape},{})).",
            atom(&operation.identity),
            operation.admitted
        )?;
    }
    Ok(())
}
