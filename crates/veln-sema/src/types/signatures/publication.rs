use super::FunctionSignature;

/// Borrowing freezes the declaration for the lifetime of the publication proof.
/// A rigid declaration-owned parameter is ground; recovery and inference slots
/// at any depth (including retained alternatives) are not.
#[derive(Clone, Copy)]
pub(crate) struct PublishedFunctionSignature<'a>(&'a FunctionSignature);

impl<'a> PublishedFunctionSignature<'a> {
    pub(crate) fn as_signature(self) -> &'a FunctionSignature {
        self.0
    }
}

impl<'a> TryFrom<&'a FunctionSignature> for PublishedFunctionSignature<'a> {
    type Error = &'a FunctionSignature;

    fn try_from(signature: &'a FunctionSignature) -> Result<Self, Self::Error> {
        if crate::semantic_model::types_are_ground(
            signature
                .params
                .iter()
                .chain(signature.variadic.iter())
                .chain(std::iter::once(&signature.return_type)),
        ) {
            Ok(Self(signature))
        } else {
            Err(signature)
        }
    }
}

// Visibility and usable representation are independent. Invalid annotations,
// path-classification stubs and pending private inference still need declaration
// identity and arity, but must never be presented as accepted signature facts.
pub(crate) enum FunctionPublication<'a> {
    Accepted(PublishedFunctionSignature<'a>),
    Recovery(&'a FunctionSignature),
}

impl<'a> From<&'a FunctionSignature> for FunctionPublication<'a> {
    fn from(signature: &'a FunctionSignature) -> Self {
        match PublishedFunctionSignature::try_from(signature) {
            Ok(signature) => Self::Accepted(signature),
            Err(signature) => Self::Recovery(signature),
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) struct PublishedModuleValueSignature<'a> {
    signature: &'a super::ModuleValueSignature,
    ty: &'a crate::semantic_model::GroundType,
}

impl<'a> PublishedModuleValueSignature<'a> {
    pub(crate) fn ty(self) -> &'a crate::semantic_model::GroundType {
        self.ty
    }

    pub(crate) fn as_signature(self) -> &'a super::ModuleValueSignature {
        self.signature
    }
}

impl std::ops::Deref for PublishedModuleValueSignature<'_> {
    type Target = super::ModuleValueSignature;

    fn deref(&self) -> &Self::Target {
        self.signature
    }
}

impl<'a> TryFrom<&'a super::ModuleValueSignature> for PublishedModuleValueSignature<'a> {
    type Error = &'a super::ModuleValueSignature;

    fn try_from(signature: &'a super::ModuleValueSignature) -> Result<Self, Self::Error> {
        match signature.ground_type() {
            Some(ty) => Ok(Self { signature, ty }),
            None => Err(signature),
        }
    }
}

/// A sealed declaration table. Incomplete entries retain diagnostic/contextual
/// shape, but only validated entries can yield a published signature witness.
/// No mutable slice or mutable signature reference escapes this table.
#[derive(Clone, Default)]
pub(in crate::types) struct FunctionSignatureFacts {
    declarations: Vec<FunctionSignature>,
    ground: Vec<bool>,
}

impl FunctionSignatureFacts {
    pub(in crate::types) fn extend(
        &mut self,
        declarations: impl IntoIterator<Item = FunctionSignature>,
    ) {
        for declaration in declarations {
            self.ground
                .push(PublishedFunctionSignature::try_from(&declaration).is_ok());
            self.declarations.push(declaration);
        }
    }

    pub(in crate::types) fn into_declarations(self) -> Vec<FunctionSignature> {
        self.declarations
    }

    pub(in crate::types) fn publications(&self) -> impl Iterator<Item = FunctionPublication<'_>> {
        self.declarations
            .iter()
            .zip(&self.ground)
            .map(|(declaration, ground)| {
                if *ground {
                    FunctionPublication::Accepted(PublishedFunctionSignature(declaration))
                } else {
                    FunctionPublication::Recovery(declaration)
                }
            })
    }
}

impl From<Vec<FunctionSignature>> for FunctionSignatureFacts {
    fn from(declarations: Vec<FunctionSignature>) -> Self {
        let ground = declarations
            .iter()
            .map(|declaration| PublishedFunctionSignature::try_from(declaration).is_ok())
            .collect();
        Self {
            declarations,
            ground,
        }
    }
}

impl std::ops::Deref for FunctionSignatureFacts {
    type Target = [FunctionSignature];

    fn deref(&self) -> &Self::Target {
        &self.declarations
    }
}

#[cfg(test)]
mod tests;
