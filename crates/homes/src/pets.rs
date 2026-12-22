//! Pets (one dog or cat at a time) and farm animals (yard-eligible homes only).

use std::collections::BTreeMap;

use crate::catalog::{HomeId, PropertyCatalog};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PetKind {
    Dog,
    Cat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimalKind {
    Chicken,
    Pig,
    Goat,
    Cow,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PetError {
    AlreadyHavePet,
    NoPetAdopted,
    UnknownHome,
    HomeHasNoYard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdoptedPet {
    pub kind: PetKind,
    pub home_id: HomeId,
}

#[derive(Debug, Clone, Default)]
pub struct Pets {
    active: Option<AdoptedPet>,
}

impl Pets {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn adopt(&mut self, kind: PetKind, home_id: HomeId) -> Result<(), PetError> {
        if self.active.is_some() {
            return Err(PetError::AlreadyHavePet);
        }
        if PropertyCatalog::home(home_id).is_none() {
            return Err(PetError::UnknownHome);
        }
        self.active = Some(AdoptedPet { kind, home_id });
        Ok(())
    }

    pub fn rehome(&mut self) -> Result<AdoptedPet, PetError> {
        self.active.take().ok_or(PetError::NoPetAdopted)
    }

    pub fn active(&self) -> Option<&AdoptedPet> {
        self.active.as_ref()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Farm {
    yard_animals: BTreeMap<HomeId, AnimalKind>,
}

impl Farm {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn place(&mut self, animal: AnimalKind, home_id: HomeId) -> Result<(), PetError> {
        let home = PropertyCatalog::home(home_id).ok_or(PetError::UnknownHome)?;
        if !home.has_yard {
            return Err(PetError::HomeHasNoYard);
        }
        self.yard_animals.insert(home_id, animal);
        Ok(())
    }

    pub fn remove(&mut self, home_id: HomeId) -> Option<AnimalKind> {
        self.yard_animals.remove(&home_id)
    }

    pub fn animal_at(&self, home_id: HomeId) -> Option<AnimalKind> {
        self.yard_animals.get(&home_id).copied()
    }
}
