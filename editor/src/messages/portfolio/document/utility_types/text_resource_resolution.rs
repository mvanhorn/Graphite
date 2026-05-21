//! Helpers that bridge the editor's font catalog/cache with the hidden `font_resource` input on Text nodes.
//!
//! Each Text node carries two inputs that describe its typeface: the visible `Font` (family + style) and a
//! hidden `font_resource` which is either `()` (use the embedded fallback font) or a `Resource` wrapping the
//! loaded font bytes. The editor is responsible for keeping the hidden input in sync with the editor-side
//! `FontCache` so the graph picks up newly loaded fonts on the next run.

use crate::messages::portfolio::document::utility_types::network_interface::{InputConnector, NodeNetworkInterface};
use graph_craft::application_io::ResourceHash;
use graph_craft::document::value::TaggedValue;
use graph_craft::document::{DocumentNodeImplementation, NodeId, NodeInput, NodeNetwork};
use graphene_std::NodeInputDecleration;
use graphene_std::text::{Font, FontCache};

const TEXT_NODE_FONT_RESOURCE_INPUT_INDEX: usize = 3;

pub fn patch_text_nodes_with_loaded_font(network_interface: &mut NodeNetworkInterface, target_font: &Font, hash: ResourceHash) -> bool {
	let updates = collect_text_node_updates(network_interface.document_network(), &[], &mut |font, current| {
		if font != target_font {
			return false;
		}
		matches!(current, TaggedValue::None)
	});

	let patched_any = !updates.is_empty();
	for (network_path, node_id, _font) in updates {
		network_interface.set_input(
			&InputConnector::node(node_id, TEXT_NODE_FONT_RESOURCE_INPUT_INDEX),
			NodeInput::value(TaggedValue::Resource(hash), false),
			&network_path,
		);
	}
	patched_any
}

pub fn fonts_missing_text_resources(network: &NodeNetwork) -> Vec<Font> {
	let updates = collect_text_node_updates(network, &[], &mut |_font, current| matches!(current, TaggedValue::None));

	let mut fonts = Vec::new();
	for (_network_path, _node_id, font) in updates {
		if !fonts.contains(&font) {
			fonts.push(font);
		}
	}
	fonts
}

pub fn refresh_text_node_font_resources(network_interface: &mut NodeNetworkInterface, font_cache: &FontCache) -> Vec<Font> {
	let updates = collect_text_node_updates(network_interface.document_network(), &[], &mut |_font, _current| true);

	let mut needs_loading = Vec::new();
	for (network_path, node_id, font) in updates {
		let current_input = network_interface
			.input_from_connector(&InputConnector::node(node_id, TEXT_NODE_FONT_RESOURCE_INPUT_INDEX), &network_path)
			.cloned();

		let current_value = current_input.as_ref().and_then(|input| input.as_value());

		if font_cache.contains(&font) {
			if matches!(current_value, Some(TaggedValue::None)) {
				if !needs_loading.contains(&font) {
					needs_loading.push(font);
				}
			}
		} else {
			if !matches!(current_value, Some(TaggedValue::None)) {
				network_interface.set_input(
					&InputConnector::node(node_id, TEXT_NODE_FONT_RESOURCE_INPUT_INDEX),
					NodeInput::value(TaggedValue::None, false),
					&network_path,
				);
			}
			if !needs_loading.contains(&font) {
				needs_loading.push(font);
			}
		}
	}

	needs_loading
}

fn collect_text_node_updates(network: &NodeNetwork, parent_path: &[NodeId], predicate: &mut dyn FnMut(&Font, &TaggedValue) -> bool) -> Vec<(Vec<NodeId>, NodeId, Font)> {
	let mut out = Vec::new();
	for (node_id, node) in network.nodes.iter() {
		if let DocumentNodeImplementation::Network(nested) = &node.implementation {
			let mut path = parent_path.to_vec();
			path.push(*node_id);
			out.extend(collect_text_node_updates(nested, &path, predicate));
			continue;
		}

		let is_text_node = matches!(&node.implementation, DocumentNodeImplementation::ProtoNode(identifier) if *identifier == graphene_std::text::text::IDENTIFIER);
		if !is_text_node {
			continue;
		}

		let Some(NodeInput::Value { tagged_value, .. }) = node.inputs.get(graphene_std::text::text::FontInput::INDEX) else {
			continue;
		};
		let TaggedValue::Font(font) = (**tagged_value).clone() else { continue };

		let Some(NodeInput::Value { tagged_value: resource_value, .. }) = node.inputs.get(TEXT_NODE_FONT_RESOURCE_INPUT_INDEX) else {
			continue;
		};

		if predicate(&font, resource_value) {
			out.push((parent_path.to_vec(), *node_id, font));
		}
	}
	out
}
