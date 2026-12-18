# frozen_string_literal: true

module Text
  def self.display_name(name)
    name.nil? ? "(missing)" : name
  end
end
