//! Vector scanners are only an optimization, so they must find exactly the same elements as the scalar scanner.

use squalr_engine_api::registries::symbols::symbol_registry::SymbolRegistry;
use squalr_engine_api::structures::data_types::data_type_ref::DataTypeRef;
use squalr_engine_api::structures::data_types::floating_point_tolerance::FloatingPointTolerance;
use squalr_engine_api::structures::data_values::data_value::DataValue;
use squalr_engine_api::structures::memory::memory_alignment::MemoryAlignment;
use squalr_engine_api::structures::scanning::comparisons::scan_compare_type::ScanCompareType;
use squalr_engine_api::structures::scanning::comparisons::scan_compare_type_delta::ScanCompareTypeDelta;
use squalr_engine_api::structures::scanning::comparisons::scan_compare_type_immediate::ScanCompareTypeImmediate;
use squalr_engine_api::structures::scanning::comparisons::scan_compare_type_relative::ScanCompareTypeRelative;
use squalr_engine_api::structures::scanning::constraints::scan_constraint::ScanConstraint;
use squalr_engine_api::structures::scanning::constraints::scan_constraint_finalized::ScanConstraintFinalized;
use squalr_engine_api::structures::scanning::filters::snapshot_region_filter::SnapshotRegionFilter;
use squalr_engine_api::structures::scanning::filters::snapshot_region_filter_collection::SnapshotRegionFilterCollection;
use squalr_engine_api::structures::scanning::memory_read_mode::MemoryReadMode;
use squalr_engine_api::structures::scanning::plans::element_scan::element_scan_plan::ElementScanPlan;
use squalr_engine_api::structures::scanning::plans::element_scan::snapshot_filter_element_scan_plan::SnapshotFilterElementScanPlan;
use squalr_engine_api::structures::snapshots::snapshot_region::SnapshotRegion;
use squalr_engine_scanning::scanners::element_scan_dispatcher::ElementScanDispatcher;
use squalr_engine_scanning::scanners::scalar::scanner_scalar_iterative::ScannerScalarIterative;
use squalr_engine_scanning::scanners::snapshot_scanner::Scanner;
use std::collections::HashMap;

const BASE_ADDRESS: u64 = 0x1000;
const MEMORY_ALIGNMENTS: [MemoryAlignment; 4] = [
    MemoryAlignment::Alignment1,
    MemoryAlignment::Alignment2,
    MemoryAlignment::Alignment4,
    MemoryAlignment::Alignment8,
];

struct SampleDataType {
    data_type_id: &'static str,
    size_in_bytes: usize,
    is_big_endian: bool,
    is_floating_point: bool,
}

const fn sample_data_type(
    data_type_id: &'static str,
    size_in_bytes: usize,
    is_big_endian: bool,
    is_floating_point: bool,
) -> SampleDataType {
    SampleDataType {
        data_type_id,
        size_in_bytes,
        is_big_endian,
        is_floating_point,
    }
}

const SAMPLE_DATA_TYPES: [SampleDataType; 18] = [
    sample_data_type("u8", 1, false, false),
    sample_data_type("i8", 1, false, false),
    sample_data_type("u16", 2, false, false),
    sample_data_type("i16", 2, false, false),
    sample_data_type("u32", 4, false, false),
    sample_data_type("i32", 4, false, false),
    sample_data_type("u64", 8, false, false),
    sample_data_type("i64", 8, false, false),
    sample_data_type("u16be", 2, true, false),
    sample_data_type("i16be", 2, true, false),
    sample_data_type("u32be", 4, true, false),
    sample_data_type("i32be", 4, true, false),
    sample_data_type("u64be", 8, true, false),
    sample_data_type("i64be", 8, true, false),
    sample_data_type("f32", 4, false, true),
    sample_data_type("f64", 8, false, true),
    sample_data_type("f32be", 4, true, true),
    sample_data_type("f64be", 8, true, true),
];

impl SampleDataType {
    fn encode(
        &self,
        sample_value: i64,
    ) -> Vec<u8> {
        let mut value_bytes = match (self.is_floating_point, self.size_in_bytes) {
            (true, 4) => (sample_value as f32).to_le_bytes().to_vec(),
            (true, _) => (sample_value as f64).to_le_bytes().to_vec(),
            (false, size_in_bytes) => sample_value.to_le_bytes()[..size_in_bytes].to_vec(),
        };

        if self.is_big_endian {
            value_bytes.reverse();
        }

        value_bytes
    }

    /// Creates previous and current values where some elements changed by each of the operations that a delta scan can look for.
    fn create_sample_region(
        &self,
        delta_value: i64,
        region_size: u64,
    ) -> SnapshotRegion {
        let minimum_signed_value = i64::MIN >> (64 - 8 * self.size_in_bytes);
        let mut current_values = Vec::new();
        let mut previous_values = Vec::new();

        while (current_values.len() as u64) < region_size {
            for previous_value in [0, 1, 6, 7, 12, 100, -1, -6, minimum_signed_value] {
                for current_value in [
                    previous_value,
                    previous_value.wrapping_add(delta_value),
                    previous_value.wrapping_sub(delta_value),
                    previous_value.wrapping_mul(delta_value),
                    previous_value.wrapping_div(delta_value),
                    previous_value.wrapping_rem(delta_value),
                    previous_value << (delta_value & 7),
                    previous_value >> (delta_value & 7),
                    previous_value & delta_value,
                    previous_value | delta_value,
                    previous_value ^ delta_value,
                ] {
                    current_values.extend(self.encode(current_value));
                    previous_values.extend(self.encode(previous_value));
                }
            }
        }

        current_values.truncate(region_size as usize);
        previous_values.truncate(region_size as usize);

        SnapshotRegion::from_current_and_previous_bytes(BASE_ADDRESS, current_values, previous_values)
    }
}

fn create_scan_constraint(
    symbol_registry: &SymbolRegistry,
    scan_compare_type: ScanCompareType,
    data_type_id: &str,
    value_bytes: Vec<u8>,
) -> ScanConstraintFinalized {
    let data_value = DataValue::new(DataTypeRef::new(data_type_id), value_bytes);

    ScanConstraintFinalized::new(
        symbol_registry,
        ScanConstraint::new(scan_compare_type, data_value, FloatingPointTolerance::default()),
    )
}

/// Expands region filters into the address of every element that they contain.
fn collect_element_addresses<'lifetime>(
    snapshot_region_filters: impl Iterator<Item = &'lifetime SnapshotRegionFilter>,
    data_type_size: u64,
    memory_alignment: MemoryAlignment,
) -> Vec<u64> {
    snapshot_region_filters
        .flat_map(|snapshot_region_filter| {
            let base_address = snapshot_region_filter.get_base_address();
            let element_count = snapshot_region_filter.get_element_count(data_type_size, memory_alignment);

            (0..element_count).map(move |element_number| base_address + element_number * memory_alignment as u64)
        })
        .collect()
}

/// Scans the region with the scanner that the planner picks, and with the scalar scanner. Returns the element addresses found by each.
fn scan_with_planned_and_scalar_scanners(
    symbol_registry: &SymbolRegistry,
    snapshot_region: &SnapshotRegion,
    scan_compare_type: ScanCompareType,
    data_type_id: &str,
    value_bytes: &[u8],
    memory_alignment: MemoryAlignment,
) -> (Vec<u64>, Vec<u64>) {
    let data_type_ref = DataTypeRef::new(data_type_id);
    let data_type_size = value_bytes.len() as u64;
    let snapshot_region_filter = SnapshotRegionFilter::new(BASE_ADDRESS, snapshot_region.get_current_values().len() as u64);
    let create_scan_constraint = || create_scan_constraint(symbol_registry, scan_compare_type, data_type_id, value_bytes.to_vec());

    let planned_results = ElementScanDispatcher::dispatch_scan(
        symbol_registry,
        snapshot_region,
        &SnapshotRegionFilterCollection::new(
            symbol_registry,
            vec![vec![snapshot_region_filter.clone()]],
            data_type_ref.clone(),
            memory_alignment,
        ),
        &ElementScanPlan::new(
            HashMap::from([(data_type_ref, vec![create_scan_constraint()])]),
            memory_alignment,
            FloatingPointTolerance::default(),
            MemoryReadMode::Skip,
            true,
            false,
        ),
    );

    let scalar_scan_constraint = create_scan_constraint();
    let scalar_scan_plan = SnapshotFilterElementScanPlan::new(&scalar_scan_constraint, memory_alignment, FloatingPointTolerance::default());
    let scalar_results = ScannerScalarIterative {}.scan_region(snapshot_region, &snapshot_region_filter, &scalar_scan_plan);

    (
        collect_element_addresses(planned_results.iter(), data_type_size, memory_alignment),
        collect_element_addresses(scalar_results.iter(), data_type_size, memory_alignment),
    )
}

fn assert_vector_scans_match_scalar_scans(
    scan_compare_types: &[ScanCompareType],
    delta_values: &[i64],
) {
    let symbol_registry = SymbolRegistry::new();
    let mut mismatches = Vec::new();

    for data_type in &SAMPLE_DATA_TYPES {
        for memory_alignment in MEMORY_ALIGNMENTS {
            let trailing_bytes = (data_type.size_in_bytes as u64).saturating_sub(memory_alignment as u64);

            // An odd element count leaves a remainder after the last full vector.
            let region_size = 333 * memory_alignment as u64 + trailing_bytes;

            for delta_value in delta_values {
                let snapshot_region = data_type.create_sample_region(*delta_value, region_size);

                for scan_compare_type in scan_compare_types {
                    let (planned_addresses, scalar_addresses) = scan_with_planned_and_scalar_scanners(
                        &symbol_registry,
                        &snapshot_region,
                        *scan_compare_type,
                        data_type.data_type_id,
                        &data_type.encode(*delta_value),
                        memory_alignment,
                    );

                    if planned_addresses != scalar_addresses {
                        mismatches.push(format!(
                            "{} {:?} {} with {:?}: found {} elements, expected {}",
                            data_type.data_type_id,
                            scan_compare_type,
                            delta_value,
                            memory_alignment,
                            planned_addresses.len(),
                            scalar_addresses.len(),
                        ));
                    }
                }
            }
        }
    }

    assert!(mismatches.is_empty(), "{} mismatches:\n{}", mismatches.len(), mismatches.join("\n"));
}

#[test]
fn immediate_scans_match_scalar_scans() {
    assert_vector_scans_match_scalar_scans(
        &[
            ScanCompareType::Immediate(ScanCompareTypeImmediate::Equal),
            ScanCompareType::Immediate(ScanCompareTypeImmediate::NotEqual),
            ScanCompareType::Immediate(ScanCompareTypeImmediate::GreaterThan),
            ScanCompareType::Immediate(ScanCompareTypeImmediate::GreaterThanOrEqual),
            ScanCompareType::Immediate(ScanCompareTypeImmediate::LessThan),
            ScanCompareType::Immediate(ScanCompareTypeImmediate::LessThanOrEqual),
        ],
        &[2, 3, -1],
    );
}

#[test]
fn relative_scans_match_scalar_scans() {
    assert_vector_scans_match_scalar_scans(
        &[
            ScanCompareType::Relative(ScanCompareTypeRelative::Changed),
            ScanCompareType::Relative(ScanCompareTypeRelative::Unchanged),
            ScanCompareType::Relative(ScanCompareTypeRelative::Increased),
            ScanCompareType::Relative(ScanCompareTypeRelative::Decreased),
        ],
        &[2, 3, -1],
    );
}

#[test]
fn arithmetic_delta_scans_match_scalar_scans() {
    assert_vector_scans_match_scalar_scans(
        &[
            ScanCompareType::Delta(ScanCompareTypeDelta::IncreasedByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::DecreasedByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::MultipliedByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::DividedByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::ModuloByX),
        ],
        &[2, 3],
    );
}

#[test]
fn overflowing_division_scans_match_scalar_scans() {
    // The sample values include the minimum signed value, which overflows when it is divided by -1.
    assert_vector_scans_match_scalar_scans(
        &[
            ScanCompareType::Delta(ScanCompareTypeDelta::DividedByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::ModuloByX),
        ],
        &[-1],
    );
}

#[test]
fn bitwise_delta_scans_match_scalar_scans() {
    assert_vector_scans_match_scalar_scans(
        &[
            ScanCompareType::Delta(ScanCompareTypeDelta::ShiftLeftByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::ShiftRightByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::LogicalAndByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::LogicalOrByX),
            ScanCompareType::Delta(ScanCompareTypeDelta::LogicalXorByX),
        ],
        &[2, 3],
    );
}

#[test]
fn sparse_scans_ignore_bytes_between_aligned_elements() {
    let symbol_registry = SymbolRegistry::new();

    for (memory_alignment, repeated_bytes) in [
        (MemoryAlignment::Alignment2, vec![0xFF, 0x00]),
        (MemoryAlignment::Alignment4, vec![0xFF, 0xFF, 0xFF, 0x00]),
        (MemoryAlignment::Alignment8, vec![0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]),
    ] {
        // Every aligned element is 0xFF, and the only zeroes are in between them.
        let snapshot_region = SnapshotRegion::from_bytes(BASE_ADDRESS, repeated_bytes.repeat(32));

        for (scan_value, expected_element_count) in [(0x00, 0), (0xFF, 32)] {
            let (planned_addresses, scalar_addresses) = scan_with_planned_and_scalar_scanners(
                &symbol_registry,
                &snapshot_region,
                ScanCompareType::Immediate(ScanCompareTypeImmediate::LessThanOrEqual),
                "u8",
                &[scan_value],
                memory_alignment,
            );

            assert_eq!(scalar_addresses.len(), expected_element_count);
            assert_eq!(planned_addresses, scalar_addresses, "{scan_value} with {memory_alignment:?}");
        }
    }
}
